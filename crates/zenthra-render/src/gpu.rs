use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use winit::window::Window;

static NEXT_GPU_GENERATION: AtomicU64 = AtomicU64::new(1);
static FIRST_FRAME_PRESENTED: AtomicBool = AtomicBool::new(false);
static VULKAN_SENTINEL_DIR: OnceLock<PathBuf> = OnceLock::new();
static VULKAN_SENTINEL_TRIPPED: OnceLock<bool> = OnceLock::new();
static VULKAN_PROBE_WRITTEN: Mutex<bool> = Mutex::new(false);

type GpuErrorReporter = Arc<dyn Fn(&str, &str) + Send + Sync>;
type GpuInfoReporter = Arc<dyn Fn(&str) + Send + Sync>;

static GPU_ERROR_REPORTER: OnceLock<GpuErrorReporter> = OnceLock::new();
static GPU_INFO_REPORTER: OnceLock<GpuInfoReporter> = OnceLock::new();

pub fn set_gpu_error_reporter(reporter: GpuErrorReporter) {
    let _ = GPU_ERROR_REPORTER.set(reporter);
}

pub fn set_gpu_info_reporter(reporter: GpuInfoReporter) {
    let _ = GPU_INFO_REPORTER.set(reporter);
}

/// Configures a writable directory for Android Vulkan crash-loop protection.
/// If a previous launch crashed natively inside a vendor Vulkan driver before Frame 1 presented,
/// subsequent launches automatically boot with OpenGL ES (`Backends::GL`).
pub fn set_vulkan_sentinel_dir(dir: PathBuf) {
    let _ = VULKAN_SENTINEL_DIR.set(dir);
}

fn is_vulkan_sentinel_tripped() -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    *VULKAN_SENTINEL_TRIPPED.get_or_init(|| {
        let Some(dir) = VULKAN_SENTINEL_DIR.get() else {
            return false;
        };
        let disabled = dir.join("vulkan_disabled_fallback.flag");
        if disabled.exists() {
            return true;
        }
        let in_progress = dir.join("vulkan_probe_in_progress.flag");
        if in_progress.exists() {
            let _ = std::fs::write(&disabled, b"1");
            let _ = std::fs::remove_file(&in_progress);
            log::warn!(
                "[Zenthra GPU] Previous Vulkan startup did not reach first frame; forcing GLES fallback"
            );
            if let Some(cb) = GPU_ERROR_REPORTER.get() {
                cb(
                    "VulkanStartupFallback",
                    "Previous launch terminated during Vulkan initialization; switched to OpenGL ES fallback",
                );
            }
            return true;
        }
        false
    })
}

fn begin_vulkan_probe_sentinel() {
    if !cfg!(target_os = "android") {
        return;
    }
    if FIRST_FRAME_PRESENTED.load(Ordering::Acquire) {
        return;
    }
    let Some(dir) = VULKAN_SENTINEL_DIR.get() else {
        return;
    };
    if let Ok(mut written) = VULKAN_PROBE_WRITTEN.lock() {
        if !*written {
            let _ = std::fs::create_dir_all(dir);
            let _ = std::fs::write(dir.join("vulkan_probe_in_progress.flag"), b"1");
            *written = true;
        }
    }
}

fn clear_vulkan_probe_sentinel() {
    if !cfg!(target_os = "android") {
        return;
    }
    let Some(dir) = VULKAN_SENTINEL_DIR.get() else {
        return;
    };
    if let Ok(mut written) = VULKAN_PROBE_WRITTEN.lock() {
        if *written {
            let _ = std::fs::remove_file(dir.join("vulkan_probe_in_progress.flag"));
            *written = false;
        }
    }
}

/// Called once the very first swapchain frame has cleanly presented to screen.
pub fn mark_first_frame_presented() {
    if !FIRST_FRAME_PRESENTED.swap(true, Ordering::AcqRel) {
        clear_vulkan_probe_sentinel();
    }
}

#[cfg(target_os = "android")]
fn read_android_sdk_int_fast() -> Option<i32> {
    extern "C" {
        fn __system_property_get(
            name: *const std::os::raw::c_char,
            value: *mut std::os::raw::c_char,
        ) -> std::os::raw::c_int;
    }
    let mut buf = [0 as std::os::raw::c_char; 92];
    let len = unsafe {
        __system_property_get(
            b"ro.build.version.sdk\0".as_ptr() as *const std::os::raw::c_char,
            buf.as_mut_ptr(),
        )
    };
    if len <= 0 {
        return None;
    }
    let bytes: &[u8] =
        unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, len as usize) };
    std::str::from_utf8(bytes).ok()?.trim().parse::<i32>().ok()
}

fn detect_android_api_and_low_ram() -> (i32, bool) {
    #[cfg(target_os = "android")]
    {
        static INFO: std::sync::OnceLock<(i32, bool)> = std::sync::OnceLock::new();
        *INFO.get_or_init(|| {
            let api_level = read_android_sdk_int_fast().unwrap_or(29);

            let mut is_low_ram = false;
            if let Ok(meminfo) = std::fs::read_to_string("/proc/meminfo") {
                for line in meminfo.lines() {
                    if let Some(rest) = line.strip_prefix("MemTotal:") {
                        if let Some(kb_str) = rest.split_whitespace().next() {
                            if let Ok(kb) = kb_str.parse::<u64>() {
                                is_low_ram = (kb / 1024) <= 4096;
                            }
                        }
                        break;
                    }
                }
            }
            (api_level, is_low_ram)
        })
    }
    #[cfg(not(target_os = "android"))]
    {
        (0, false)
    }
}

/// Returns `true` for older Midgard/Bifrost/early-Valhall ARM Mali Vulkan 1.1 drivers
/// (e.g. Mali-G76 on Galaxy S10+, Mali-G57 on Tab A9 / Redmi Note 10T) that are prone
/// to `libvulkan_mali.so` SIGSEGV crashes on Naga SPIR-V pipelines, while keeping Vulkan
/// enabled on newer 3-digit Mali-G710/G715/G720/Immortalis GPUs.
fn is_legacy_mali_vulkan_driver(adapter_name: &str) -> bool {
    let upper = adapter_name.to_ascii_uppercase();
    let Some(pos) = upper.find("MALI-") else {
        return false;
    };
    let tail = &upper[pos + 5..];
    if tail.starts_with('T') {
        return true;
    }
    if let Some(digits_str) = tail.strip_prefix('G') {
        let num_len = digits_str
            .bytes()
            .take_while(|b| b.is_ascii_digit())
            .count();
        if let Ok(model_num) = digits_str[..num_len].parse::<u32>() {
            // 2-digit Mali-G31..G78 are Midgard/Bifrost/1st-2nd gen Valhall;
            // 3-digit Mali-G310/G510/G610/G710/G715/G720+ are modern Valhall/5th-gen.
            return model_num < 100;
        }
    }
    false
}

fn should_prefer_gles_first() -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    if is_vulkan_sentinel_tripped() {
        return true;
    }
    let (api_level, is_low_ram) = detect_android_api_and_low_ram();
    // Android 12L and older (SDK <= 32) ship frozen pre-2022 OEM Vulkan 1.1 drivers
    // (such as Samsung S10+ One UI 4.1 & MIUI Android 12) where GLES is far more reliable.
    api_level <= 32 || is_low_ram
}

pub struct GpuContext {
    pub generation: u64,
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub size: winit::dpi::PhysicalSize<u32>,
    pub scale_factor: f64,
    pub is_gl_or_downlevel: bool,
    pub max_texture_dimension_2d: u32,
}

impl Drop for GpuContext {
    fn drop(&mut self) {
        // Skip blocking GPU poll while already unwinding from a panic so wgpu
        // cannot trigger a secondary `panic in a destructor during cleanup`.
        if std::thread::panicking() {
            return;
        }
        // On Android, polling indefinitely during Activity pause/surface teardown can
        // stall `android_main` past the 5s ANR watchdog if ANativeWindow is invalid.
        let poll_mode = if cfg!(target_os = "android") {
            wgpu::PollType::Poll
        } else {
            wgpu::PollType::wait_indefinitely()
        };
        let _ = self.device.poll(poll_mode);
    }
}

async fn init_surface_with_backend(
    window: Arc<Window>,
    size: winit::dpi::PhysicalSize<u32>,
    backends: wgpu::Backends,
    low_ram: bool,
) -> Option<(
    wgpu::Surface<'static>,
    wgpu::Adapter,
    wgpu::Device,
    wgpu::Queue,
    wgpu::SurfaceConfiguration,
)> {
    let probing_vulkan_on_android =
        cfg!(target_os = "android") && backends.contains(wgpu::Backends::VULKAN);
    if probing_vulkan_on_android && is_vulkan_sentinel_tripped() && backends == wgpu::Backends::VULKAN
    {
        return None;
    }
    if probing_vulkan_on_android {
        begin_vulkan_probe_sentinel();
    }

    let result = async {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: wgpu::InstanceFlags::default(),
            memory_budget_thresholds: Default::default(),
            backend_options: Default::default(),
            display: Default::default(),
        });
        let surface = instance.create_surface(window).ok()?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: if low_ram {
                    wgpu::PowerPreference::LowPower
                } else {
                    wgpu::PowerPreference::HighPerformance
                },
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok()?;
        if !adapter.is_surface_supported(&surface) {
            return None;
        }

        let adapter_info = adapter.get_info();
        if cfg!(target_os = "android")
            && matches!(adapter_info.backend, wgpu::Backend::Vulkan)
            && is_legacy_mali_vulkan_driver(&adapter_info.name)
        {
            log::info!(
                "[Zenthra GPU] Skipping Vulkan on legacy Mali driver '{}'; falling back to GLES",
                adapter_info.name
            );
            return None;
        }

        let surface_caps = surface.get_capabilities(&adapter);
        if surface_caps.formats.is_empty() || surface_caps.alpha_modes.is_empty() {
            log::warn!(
                "[Zenthra GPU] Backend {:?} returned empty surface capabilities; trying fallback",
                adapter_info.backend
            );
            return None;
        }

        let memory_hints = if low_ram {
            wgpu::MemoryHints::MemoryUsage
        } else {
            wgpu::MemoryHints::Performance
        };
        let mut device_pair = None;
        for limits in [
            adapter.limits(),
            wgpu::Limits::default(),
            wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        ] {
            if let Ok(pair) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("Zenthra Device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: limits,
                    memory_hints: memory_hints.clone(),
                    trace: wgpu::Trace::Off,
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                })
                .await
            {
                device_pair = Some(pair);
                break;
            }
        }
        let (device, queue) = device_pair?;

        let surface_format = surface_caps
            .formats
            .iter()
            .find(|f| !f.is_srgb())
            .copied()
            .unwrap_or(surface_caps.formats[0]);

        let alpha_mode = if surface_caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PostMultiplied)
        {
            wgpu::CompositeAlphaMode::PostMultiplied
        } else if surface_caps
            .alpha_modes
            .contains(&wgpu::CompositeAlphaMode::PreMultiplied)
        {
            wgpu::CompositeAlphaMode::PreMultiplied
        } else {
            surface_caps.alpha_modes[0]
        };

        let present_mode = if cfg!(target_os = "android") {
            if surface_caps.present_modes.contains(&wgpu::PresentMode::Fifo)
                || surface_caps.present_modes.is_empty()
            {
                wgpu::PresentMode::AutoVsync
            } else {
                surface_caps.present_modes[0]
            }
        } else if surface_caps
            .present_modes
            .contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::AutoVsync
        };

        let desired_lat = if cfg!(target_os = "android") { 2 } else { 1 };

        let max_dim = device.limits().max_texture_dimension_2d.max(1);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1).min(max_dim),
            height: size.height.max(1).min(max_dim),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: desired_lat,
        };

        let configured_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            surface.configure(&device, &config);
        }))
        .is_ok();
        if !configured_ok {
            log::error!(
                "[Zenthra GPU] surface.configure panicked on {:?}; trying next backend",
                adapter_info.backend
            );
            return None;
        }

        Some((surface, adapter, device, queue, config))
    }
    .await;

    if result.is_none() && probing_vulkan_on_android {
        clear_vulkan_probe_sentinel();
    }
    result
}

impl GpuContext {
    pub async fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let (_, is_low_ram) = detect_android_api_and_low_ram();
        let backend_order = if should_prefer_gles_first() {
            [wgpu::Backends::GL, wgpu::Backends::VULKAN, wgpu::Backends::all()]
        } else {
            [wgpu::Backends::VULKAN, wgpu::Backends::GL, wgpu::Backends::all()]
        };

        let mut picked = None;
        for backends in backend_order {
            if let Some(found) =
                init_surface_with_backend(window.clone(), size, backends, is_low_ram).await
            {
                picked = Some(found);
                break;
            }
        }
        let (surface, adapter, device, queue, config) =
            picked.expect("Failed to initialize any wgpu GPU backend");
        if matches!(adapter.get_info().backend, wgpu::Backend::Gl) {
            clear_vulkan_probe_sentinel();
        }
        device.on_uncaptured_error(Arc::new(|err| {
            let msg = format!("{err}");
            log::error!("[Zenthra GPU] Uncaptured wgpu error: {msg}");
            if let Some(cb) = GPU_ERROR_REPORTER.get() {
                cb("GpuUncapturedError", &msg);
            }
        }));
        device.set_device_lost_callback(|reason, msg| {
            let detail = format!("reason={reason:?}, message={msg}");
            log::error!("[Zenthra GPU] Device lost: {detail}");
            if let Some(cb) = GPU_ERROR_REPORTER.get() {
                cb("GpuDeviceLost", &detail);
            }
        });

        let info = adapter.get_info();
        let dev_limits = device.limits();
        let is_gl_or_downlevel = matches!(info.backend, wgpu::Backend::Gl)
            || dev_limits.max_texture_dimension_2d <= 4096;
        let max_texture_dimension_2d = dev_limits.max_texture_dimension_2d;
        if let Some(cb) = GPU_INFO_REPORTER.get() {
            let summary = format!(
                "backend={:?}, adapter={}, type={:?}, driver={} ({}), max_tex={}, gl_downlevel={}",
                info.backend,
                info.name,
                info.device_type,
                info.driver,
                info.driver_info,
                max_texture_dimension_2d,
                is_gl_or_downlevel,
            );
            cb(&summary);
        }

        let scale_factor = window.scale_factor();

        Self {
            generation: NEXT_GPU_GENERATION.fetch_add(1, Ordering::Relaxed),
            device: Arc::new(device),
            queue: Arc::new(queue),
            surface,
            config,
            size,
            scale_factor,
            is_gl_or_downlevel,
            max_texture_dimension_2d,
        }
    }

    pub fn resize(&mut self, new_size: winit::dpi::PhysicalSize<u32>, scale_factor: f64) {
        if new_size.width > 0 && new_size.height > 0 {
            let max_dim = self.max_texture_dimension_2d.max(1);
            self.size = new_size;
            self.scale_factor = scale_factor;
            self.config.width = new_size.width.min(max_dim);
            self.config.height = new_size.height.min(max_dim);
            let poll_mode = if cfg!(target_os = "android") {
                wgpu::PollType::Poll
            } else {
                wgpu::PollType::wait_indefinitely()
            };
            let _ = self.device.poll(poll_mode);
            self.surface.configure(&self.device, &self.config);
        }
    }
}
