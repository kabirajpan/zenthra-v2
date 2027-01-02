use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use winit::window::Window;

static NEXT_GPU_GENERATION: AtomicU64 = AtomicU64::new(1);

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

fn detect_android_api_and_low_ram() -> (i32, bool) {
    #[cfg(target_os = "android")]
    {
        static INFO: std::sync::OnceLock<(i32, bool)> = std::sync::OnceLock::new();
        *INFO.get_or_init(|| {
            let mut api_level = 29;
            if let Ok(prop) = std::fs::read_to_string("/system/build.prop") {
                for line in prop.lines() {
                    if let Some(v) = line.strip_prefix("ro.build.version.sdk=") {
                        if let Ok(parsed) = v.trim().parse::<i32>() {
                            api_level = parsed;
                            break;
                        }
                    }
                }
            } else if let Ok(out) = std::process::Command::new("getprop")
                .arg("ro.build.version.sdk")
                .output()
            {
                if let Ok(s) = std::str::from_utf8(&out.stdout) {
                    if let Ok(parsed) = s.trim().parse::<i32>() {
                        api_level = parsed;
                    }
                }
            }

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

fn should_prefer_gles_first() -> bool {
    if !cfg!(target_os = "android") {
        return false;
    }
    let (api_level, is_low_ram) = detect_android_api_and_low_ram();
    api_level < 29 || is_low_ram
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
    backends: wgpu::Backends,
    low_ram: bool,
) -> Option<(wgpu::Surface<'static>, wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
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
    let memory_hints = if low_ram {
        wgpu::MemoryHints::MemoryUsage
    } else {
        wgpu::MemoryHints::Performance
    };
    for limits in [
        adapter.limits(),
        wgpu::Limits::default(),
        wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
    ] {
        if let Ok((device, queue)) = adapter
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
            return Some((surface, adapter, device, queue));
        }
    }
    None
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
                init_surface_with_backend(window.clone(), backends, is_low_ram).await
            {
                picked = Some(found);
                break;
            }
        }
        let (surface, adapter, device, queue) = picked.expect("Failed to initialize any wgpu GPU backend");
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

        let surface_caps = surface.get_capabilities(&adapter);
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
            wgpu::PresentMode::AutoVsync
        } else if surface_caps
            .present_modes
            .contains(&wgpu::PresentMode::Mailbox)
        {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::AutoVsync
        };

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format: surface_format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode,
            alpha_mode,
            view_formats: vec![],
            desired_maximum_frame_latency: if cfg!(target_os = "android") { 2 } else { 1 },
        };
        surface.configure(&device, &config);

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
            self.size = new_size;
            self.scale_factor = scale_factor;
            self.config.width = new_size.width;
            self.config.height = new_size.height;
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            self.surface.configure(&self.device, &self.config);
        }
    }
}
