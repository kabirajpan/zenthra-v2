use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use winit::window::Window;

static NEXT_GPU_GENERATION: AtomicU64 = AtomicU64::new(1);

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

async fn init_surface_with_backend(
    window: Arc<Window>,
    backends: wgpu::Backends,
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
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .ok()?;
    if !adapter.is_surface_supported(&surface) {
        return None;
    }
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
                memory_hints: Default::default(),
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

        let mut picked = None;
        for backends in [
            wgpu::Backends::VULKAN,
            wgpu::Backends::GL,
            wgpu::Backends::all(),
        ] {
            if let Some(found) = init_surface_with_backend(window.clone(), backends).await {
                picked = Some(found);
                break;
            }
        }
        let (surface, adapter, device, queue) = picked.expect("Failed to initialize any wgpu GPU backend");

        let info = adapter.get_info();
        let dev_limits = device.limits();
        let is_gl_or_downlevel = matches!(info.backend, wgpu::Backend::Gl)
            || dev_limits.max_texture_dimension_2d <= 4096;
        let max_texture_dimension_2d = dev_limits.max_texture_dimension_2d;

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
            self.surface.configure(&self.device, &self.config);
        }
    }
}
