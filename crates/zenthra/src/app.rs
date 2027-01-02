use zenthra_platform::app::{App as PlatformApp, Frame};
use zenthra_render::{
    run_kawase_backdrop, run_kawase_blur, BlitPipeline, BlurPipeline, BlurScratch, RectPipeline,
};
use zenthra_text::prelude::*;
use zenthra_widgets::ui::DrawCommand;
use zenthra_widgets::Ui;

pub struct CustomRenderContext<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub target_view: &'a wgpu::TextureView,
    pub target_format: wgpu::TextureFormat,
    pub target_width: u32,
    pub target_height: u32,
    pub viewport_px: [f32; 4],
    pub scissor_px: [u32; 4],
    pub scale_factor: f32,
    pub elapsed_s: f32,
    pub gpu_generation: u64,
    pub payload: &'a dyn std::any::Any,
}

pub type CustomRenderHook = Box<dyn FnMut(CustomRenderContext<'_>) + Send>;

pub struct App {
    platform: PlatformApp,
    fonts: Vec<String>,
    font_data: Vec<Vec<u8>>,
    custom_shaders: Vec<(&'static str, &'static str)>,
    custom_renderers: Vec<(&'static str, CustomRenderHook)>,
    backdrop_tint: Option<zenthra_core::Color>,
    backdrop_opacity: Option<f32>,
    backdrop_filter: Option<zenthra_core::BackdropFilter>,
}

struct MouseMoveState {
    screen_rects: Vec<zenthra_core::Rect>,
    last_rendered_mouse: Option<(f32, f32)>,
    has_active_drag: bool,
    is_mouse_down: bool,
    scale_factor: f32,
}

impl App {
    pub fn new() -> Self {
        Self {
            platform: PlatformApp::new(),
            fonts: Vec::new(),
            font_data: Vec::new(),
            custom_shaders: Vec::new(),
            custom_renderers: Vec::new(),
            backdrop_tint: None,
            backdrop_opacity: None,
            backdrop_filter: None,
        }
    }

    pub fn register_custom_shader(mut self, id: &'static str, source: &'static str) -> Self {
        self.custom_shaders.push((id, source));
        self
    }

    pub fn register_custom_renderer<F>(mut self, id: &'static str, hook: F) -> Self
    where
        F: FnMut(CustomRenderContext<'_>) + Send + 'static,
    {
        self.custom_renderers.push((id, Box::new(hook)));
        self
    }

    pub fn load_font_path(mut self, path: &str) -> Self {
        self.fonts.push(path.to_string());
        self
    }

    pub fn load_font_data(mut self, data: Vec<u8>) -> Self {
        self.font_data.push(data);
        self
    }

    pub fn title(mut self, t: &str) -> Self {
        self.platform = self.platform.title(t);
        self
    }
    pub fn app_id(mut self, id: impl Into<String>) -> Self {
        self.platform = self.platform.app_id(id);
        self
    }
    pub fn icon(mut self, icon: winit::window::Icon) -> Self {
        self.platform = self.platform.icon(icon);
        self
    }
    pub fn icon_from_rgba(
        mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<Self, winit::window::BadIcon> {
        let icon = winit::window::Icon::from_rgba(rgba, width, height)?;
        self.platform = self.platform.icon(icon);
        Ok(self)
    }
    pub fn size(mut self, w: u32, h: u32) -> Self {
        self.platform = self.platform.size(w, h);
        self
    }
    pub fn decorations(mut self, dec: bool) -> Self {
        self.platform = self.platform.decorations(dec);
        self
    }
    pub fn transparent(mut self, trans: bool) -> Self {
        self.platform = self.platform.transparent(trans);
        self
    }
    pub fn blur(mut self, blur_state: bool) -> Self {
        self.platform = self.platform.blur(blur_state);
        self
    }
    pub fn backdrop_tint(mut self, tint: zenthra_core::Color) -> Self {
        self.backdrop_tint = Some(tint);
        if tint.a < 1.0 {
            self.platform = self.platform.transparent(true);
        }
        self
    }
    pub fn bg(mut self, color: zenthra_core::Color) -> Self {
        self.backdrop_tint = Some(color);
        if color.a < 1.0 {
            self.platform = self.platform.transparent(true);
        }
        self
    }
    pub fn backdrop_filter(mut self, filter: zenthra_core::BackdropFilter) -> Self {
        self.backdrop_filter = Some(filter.clone());
        let mut transparent = false;
        let mut blur = false;
        for f in &filter.filters {
            match f {
                zenthra_core::Filter::Blur(_, _) => {
                    blur = true;
                    transparent = true;
                }
                zenthra_core::Filter::Opacity(alpha) => {
                    if *alpha < 1.0 {
                        transparent = true;
                    }
                }
                _ => {}
            }
        }
        if transparent {
            self.platform = self.platform.transparent(true);
        }
        if blur {
            self.platform = self.platform.blur(true);
        }
        self
    }

    pub fn with_ui<F>(mut self, mut f: F) -> Self
    where
        F: FnMut(&mut Ui) + 'static,
    {
        let mouse_move_state = std::rc::Rc::new(std::cell::RefCell::new(MouseMoveState {
            screen_rects: Vec::new(),
            last_rendered_mouse: None,
            has_active_drag: false,
            is_mouse_down: false,
            scale_factor: 1.0,
        }));

        let filter_state = mouse_move_state.clone();
        self.platform = self.platform.with_cursor_filter(move |x, y| {
            let s = filter_state.borrow();
            if s.is_mouse_down || s.has_active_drag || s.screen_rects.is_empty() {
                return true;
            }
            let prev_mouse = match s.last_rendered_mouse {
                Some((px, py)) => zenthra_core::Point::new(px, py),
                None => return true,
            };
            let sf = s.scale_factor.max(0.1);
            let new_mouse = zenthra_core::Point::new(x as f32 / sf, y as f32 / sf);
            for rect in &s.screen_rects {
                let was_in = rect.contains(prev_mouse);
                let is_in = rect.contains(new_mouse);
                if was_in != is_in {
                    return true;
                }
            }
            false
        });
        let render_move_state = mouse_move_state;
        let mut rect_pipeline: Option<RectPipeline> = None;
        let mut image_pipeline: Option<zenthra_render::ImagePipeline> = None;
        let mut blur_pipeline: Option<BlurPipeline> = None;
        let mut blit_pipeline: Option<BlitPipeline> = None;
        let mut blur_scratch: Option<BlurScratch> = None;
        let mut texture_cache: std::collections::HashMap<
            zenthra_core::ImageSource,
            (std::sync::Arc<wgpu::BindGroup>, u32, u32),
        > = std::collections::HashMap::new();
        let mut stream_textures: std::collections::HashMap<
            u64,
            (
                wgpu::Texture,
                std::sync::Arc<wgpu::BindGroup>,
                u32,
                u32,
                u64,
            ),
        > = std::collections::HashMap::new();
        let mut image_sizes: std::collections::HashMap<zenthra_core::ImageSource, (u32, u32)> =
            std::collections::HashMap::new();
        let mut texture_lru: std::collections::VecDeque<zenthra_core::ImageSource> =
            std::collections::VecDeque::new();
        let mut loading_textures: std::collections::HashSet<zenthra_core::ImageSource> =
            std::collections::HashSet::new();
        let mut failed_textures: std::collections::HashSet<zenthra_core::ImageSource> =
            std::collections::HashSet::new();
        let active_tex_loads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (tx, rx) = std::sync::mpsc::channel::<(
            u64,
            zenthra_core::ImageSource,
            Result<(wgpu::BindGroup, u32, u32), String>,
        )>();
        let mut zentype: Option<Zentype> = None;
        let mut focused_id: Option<zenthra_core::Id> = None;
        let mut state: std::collections::HashMap<zenthra_core::Id, (f32, f32)> =
            std::collections::HashMap::new();
        let mut cursor_state: std::collections::HashMap<zenthra_core::Id, usize> =
            std::collections::HashMap::new();
        let mut interaction_state: std::collections::HashMap<zenthra_core::Id, f32> =
            std::collections::HashMap::new();
        let mut mouse_pos: (f32, f32) = (0.0, 0.0);
        let mut ui_mouse_down = false;
        let mut active_drag: Option<zenthra_widgets::ui::ScrollDrag> = None;
        let mut active_widget_id: Option<zenthra_core::Id> = None;
        let mut layout_cache: std::collections::HashMap<
            zenthra_core::Id,
            (zenthra_core::Rect, u64),
        > = std::collections::HashMap::new();
        let mut screen_layout_cache: std::collections::HashMap<
            zenthra_core::Id,
            zenthra_core::Rect,
        > = std::collections::HashMap::new();
        let mut widget_window_map: std::collections::HashMap<zenthra_core::Id, zenthra_core::Id> =
            std::collections::HashMap::new();
        let mut prev_active_overlays: Vec<zenthra_core::Id> = Vec::new();
        let mut prev_occlusion_ids: Vec<zenthra_core::Id> = Vec::new();
        let mut prev_blocking_surfaces: Vec<zenthra_widgets::ui::BlockingSurface> = Vec::new();
        let mut prev_paint_spans: std::collections::HashMap<
            zenthra_core::Id,
            zenthra_widgets::ui::PaintSpan,
        > = std::collections::HashMap::new();
        let mut prev_modal_active: bool = false;
        let mut is_touch_pointer = false;
        let mut touch_down = false;
        let start_time = std::time::Instant::now();

        let fonts = std::mem::take(&mut self.fonts);
        let font_data_list = std::mem::take(&mut self.font_data);
        let custom_shaders_list = std::mem::take(&mut self.custom_shaders);
        let custom_shaders_map: std::collections::HashMap<&'static str, &'static str> =
            custom_shaders_list.into_iter().collect();
        let custom_renderers_list = std::mem::take(&mut self.custom_renderers);
        let mut custom_renderers_map: std::collections::HashMap<&'static str, CustomRenderHook> =
            custom_renderers_list.into_iter().collect();
        let mut custom_pipelines: std::collections::HashMap<&'static str, wgpu::RenderPipeline> =
            std::collections::HashMap::new();
        let mut rect_vbuf_pool: Vec<(wgpu::Buffer, u64)> = Vec::new();
        let mut image_vbuf_pool: Vec<(wgpu::Buffer, u64)> = Vec::new();
        let mut active_gpu_gen: u64 = 0;

        let is_transparent = self.platform.is_transparent();
        let backdrop_tint = self.backdrop_tint;
        let backdrop_opacity = self.backdrop_opacity;
        let backdrop_filter = self.backdrop_filter.clone();
        self.platform = self.platform.with_ui(move |frame: &mut Frame| {
            let elapsed = start_time.elapsed().as_secs_f32();
            let cur_gpu_gen = frame.window.gpu.generation;
            if active_gpu_gen != 0 && cur_gpu_gen != active_gpu_gen {
                rect_pipeline = None;
                image_pipeline = None;
                blur_pipeline = None;
                blit_pipeline = None;
                blur_scratch = None;
                zentype = None;
                texture_cache.clear();
                stream_textures.clear();
                image_sizes.clear();
                texture_lru.clear();
                loading_textures.clear();
                failed_textures.clear();
                custom_pipelines.clear();
                rect_vbuf_pool.clear();
                image_vbuf_pool.clear();
            }
            active_gpu_gen = cur_gpu_gen;
            let device = frame.window.gpu.device.clone();
            let queue = &frame.window.gpu.queue;
            let config = &frame.window.gpu.config;
            let width = frame.window.width().max(1);
            let height = frame.window.height().max(1);
            let sf = frame.scale_factor() as f32;
            let mut next_layout_cache = std::collections::HashMap::new();
            let mut next_screen_layout_cache = std::collections::HashMap::new();
            let mut next_widget_window_map = std::collections::HashMap::new();

            // Initialize or update the Zentype engine
            let engine = zentype.get_or_insert_with(|| {
                let engine = Zentype::new(device.clone(), queue, config);
                for font_path in &fonts {
                    if let Err(e) = engine.font_system().lock().unwrap().db_mut().load_font_file(font_path) {
                        eprintln!("Failed to load custom font {}: {:?}", font_path, e);
                    }
                }
                for data in &font_data_list {
                    engine.font_system().lock().unwrap().db_mut().load_font_data(data.clone());
                }
                zenthra_text::defaults::cosmic_font::invalidate_shape_cache();
                engine
            });

            let mut needs_redraw = false;

            // Process async loaded textures (discard stale BindGroups from a destroyed wgpu::Device after resume)
            while let Ok((tex_gpu_gen, source, result)) = rx.try_recv() {
                if tex_gpu_gen != cur_gpu_gen {
                    continue;
                }
                loading_textures.remove(&source);
                match result {
                    Ok((bg, w, h)) => {
                        let is_thumbnail = matches!(source, zenthra_core::ImageSource::Thumbnail(_));
                        if is_thumbnail {
                            let thumb_count = texture_cache.keys().filter(|k| matches!(k, zenthra_core::ImageSource::Thumbnail(_))).count();
                            if thumb_count >= 1000 {
                                if let Some(idx) = texture_lru.iter().position(|k| matches!(k, zenthra_core::ImageSource::Thumbnail(_))) {
                                    if let Some(lru_key) = texture_lru.remove(idx) {
                                        texture_cache.remove(&lru_key);
                                        image_sizes.remove(&lru_key);
                                    }
                                }
                            }
                        } else {
                            let full_count = texture_cache.keys().filter(|k| !matches!(k, zenthra_core::ImageSource::Thumbnail(_))).count();
                            if full_count >= 256 {
                                if let Some(idx) = texture_lru.iter().position(|k| !matches!(k, zenthra_core::ImageSource::Thumbnail(_))) {
                                    if let Some(lru_key) = texture_lru.remove(idx) {
                                        texture_cache.remove(&lru_key);
                                        image_sizes.remove(&lru_key);
                                    }
                                }
                            }
                        }
                        texture_cache.insert(source.clone(), (std::sync::Arc::new(bg), w, h));
                        image_sizes.insert(source.clone(), (w, h));
                        
                        if let Some(pos) = texture_lru.iter().position(|x| *x == source) {
                            texture_lru.remove(pos);
                        }
                        texture_lru.push_back(source);
                        needs_redraw = true;
                    }
                    Err(e) => {
                        failed_textures.insert(source);
                        eprintln!("Background texture load failed: {}", e);
                    }
                }
            }

            // Update persistent mouse pos from current frame events
            let mut ui_clicked = false;
                        #[allow(unused_mut)]
                        let mut ui_right_clicked = false;
            let frame_has_touch = frame.events.iter().any(|e| {
                matches!(
                    e,
                    zenthra_platform::event::PlatformEvent::Touch { .. }
                        | zenthra_platform::event::PlatformEvent::Tap { .. }
                        | zenthra_platform::event::PlatformEvent::TouchScroll { .. }
                        | zenthra_platform::event::PlatformEvent::PinchZoom { .. }
                        | zenthra_platform::event::PlatformEvent::PinchPan { .. }
                        | zenthra_platform::event::PlatformEvent::PinchRotate { .. }
                )
            });
            for event in frame.events {
                match event {
                    zenthra_platform::event::PlatformEvent::Touch { phase, x, y, .. } => {
                        is_touch_pointer = true;
                        mouse_pos = (*x as f32 / sf, *y as f32 / sf);
                        match phase {
                            winit::event::TouchPhase::Started => {
                                touch_down = true;
                            }
                            winit::event::TouchPhase::Moved => {
                                touch_down = true;
                            }
                            winit::event::TouchPhase::Ended
                            | winit::event::TouchPhase::Cancelled => {
                                touch_down = false;
                            }
                        }
                    }
                    zenthra_platform::event::PlatformEvent::MouseMoved { x, y } => {
                        if !frame_has_touch {
                            is_touch_pointer = false;
                            touch_down = false;
                        }
                        mouse_pos = (*x as f32 / sf, *y as f32 / sf);
                        if !is_touch_pointer || ui_mouse_down || active_drag.is_some() {
                            needs_redraw = true;
                        }
                    }
                    zenthra_platform::event::PlatformEvent::MouseWheel { .. } => {
                        if !frame_has_touch {
                            is_touch_pointer = false;
                        }
                        needs_redraw = true;
                    }
                    zenthra_platform::event::PlatformEvent::TouchScroll { .. } => {
                        is_touch_pointer = true;
                        needs_redraw = true;
                    }
                    zenthra_platform::event::PlatformEvent::MouseButton { button: _button, state } => {
                        let _was_down = ui_mouse_down;
                        ui_mouse_down = *state == winit::event::ElementState::Pressed;
                        if ui_mouse_down && !_was_down {
                            #[cfg(not(target_os = "android"))]
                            {
                                ui_clicked = true;
                            }
                            if *_button == winit::event::MouseButton::Right {
                                ui_right_clicked = true;
                            }
                        }
                        // Only clear active_drag on a real release event,
                        // and let the UI handle the rest.
                        if !ui_mouse_down {
                            active_drag = None;
                            active_widget_id = None;
                        }
                        needs_redraw = true;
                    }
                    zenthra_platform::event::PlatformEvent::Tap { x, y } => {
                        mouse_pos = (*x as f32 / sf, *y as f32 / sf);
                        ui_clicked = true;
                        needs_redraw = true;
                    }
                    zenthra_platform::event::PlatformEvent::PinchZoom { .. }
                    | zenthra_platform::event::PlatformEvent::PinchPan { .. }
                    | zenthra_platform::event::PlatformEvent::PinchRotate { .. } => {
                        needs_redraw = true;
                    }
                    zenthra_platform::event::PlatformEvent::KeyDown { key } => {
                        match key {
                            winit::keyboard::KeyCode::ControlLeft | winit::keyboard::KeyCode::ControlRight |
                            winit::keyboard::KeyCode::SuperLeft | winit::keyboard::KeyCode::SuperRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_C001), 1.0);
                            }
                            winit::keyboard::KeyCode::ShiftLeft | winit::keyboard::KeyCode::ShiftRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_581F), 1.0);
                            }
                            winit::keyboard::KeyCode::AltLeft | winit::keyboard::KeyCode::AltRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_A170), 1.0);
                            }
                            _ => {}
                        }
                    }
                    zenthra_platform::event::PlatformEvent::KeyUp { key } => {
                        match key {
                            winit::keyboard::KeyCode::ControlLeft | winit::keyboard::KeyCode::ControlRight |
                            winit::keyboard::KeyCode::SuperLeft | winit::keyboard::KeyCode::SuperRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_C001), 0.0);
                            }
                            winit::keyboard::KeyCode::ShiftLeft | winit::keyboard::KeyCode::ShiftRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_581F), 0.0);
                            }
                            winit::keyboard::KeyCode::AltLeft | winit::keyboard::KeyCode::AltRight => {
                                interaction_state.insert(zenthra_core::Id::from_u64(0xFEED_A170), 0.0);
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }

            // Ensure the engine's projection matrix matches the current window size and reset per-frame pools
            engine.begin_frame();
            engine.resize(queue, width, height);

            let rp = rect_pipeline.get_or_insert_with(|| RectPipeline::new(&device, config.format));
            let ip = image_pipeline
                .get_or_insert_with(|| zenthra_render::ImagePipeline::new(&device, config.format));
            ip.prepare(queue, width, height);

            let font_system = engine.font_system();
            let (logical_w, logical_h) = (width as f32 / sf, height as f32 / sf);


            {
                let (next_blockers, next_spans, draws, overlays) = {
                    let mut ui = Ui::new(
                        logical_w as u32,
                        logical_h as u32,
                        frame.scale_factor(),
                        Some(font_system),
                        frame.events.to_vec(),
                        focused_id,
                        mouse_pos,
                        ui_mouse_down,
                        &mut state,
                        &mut cursor_state,
                        &mut interaction_state,
                        active_drag,
                        active_widget_id,
                        ui_clicked,
                        ui_right_clicked,
                        elapsed,
                        &layout_cache,
                        &mut next_layout_cache,
                        &screen_layout_cache,
                        &mut next_screen_layout_cache,
                        &widget_window_map,
                        &mut next_widget_window_map,
                        &image_sizes,
                    )
                    .with_active_overlays(prev_active_overlays.clone())
                    .with_prev_occlusion_ids(prev_occlusion_ids.clone())
                    .with_prev_modal_active(prev_modal_active)
                    .with_hit_test_data(&prev_blocking_surfaces, &prev_paint_spans)
                    .with_pointer_mode(is_touch_pointer, touch_down)
                    .with_gpu_capabilities(
                        frame.window.gpu.is_gl_or_downlevel,
                        frame.window.gpu.max_texture_dimension_2d,
                    );

                    f(&mut ui);

                    // Clear stale modal & overlay flags instead of retaining dead 0.0 entries forever
                    let shown_windows: std::collections::HashSet<zenthra_core::Id> = ui.window_overlays.iter().map(|(id, _)| *id).collect();
                    let mut keys_to_remove = Vec::new();
                    let mut next_modal_active = ui.modal_active;
                    for (&key, &val) in ui.interaction_state.iter() {
                        let raw = key.raw();
                        let flag_type = raw & 0xFF;
                        if flag_type == 5 {
                            if val > 0.5 {
                                let win_id = zenthra_core::Id::from_u64(raw >> 8);
                                if !shown_windows.contains(&win_id) && !ui.active_overlays.contains(&win_id) && ui.modal_window_id != Some(win_id) && !ui.modal_active {
                                    keys_to_remove.push(key);
                                } else {
                                    next_modal_active = true;
                                }
                            } else {
                                keys_to_remove.push(key);
                            }
                        } else if flag_type == 99 {
                            if val > 0.5 {
                                let masked_id = raw >> 8;
                                let matches_any = ui.active_overlays.iter().any(|&o| (o.raw() & 0x00FF_FFFF_FFFF_FFFF) == masked_id);
                                if !matches_any {
                                    keys_to_remove.push(key);
                                }
                            } else {
                                keys_to_remove.push(key);
                            }
                        }
                    }
                    for key in keys_to_remove {
                        ui.interaction_state.remove(&key);
                    }

                    // Clear overlay flags for any overlay active in prev frame that was closed in this frame
                    for &prev_id in &prev_active_overlays {
                        if !ui.active_overlays.contains(&prev_id) {
                            let k = zenthra_widgets::overlay_key(prev_id);
                            ui.interaction_state.remove(&k);
                        }
                    }
                    // Ensure all currently active overlays have their overlay flag set to 1.0
                    for &curr_id in &ui.active_overlays {
                        let k = zenthra_widgets::overlay_key(curr_id);
                        ui.interaction_state.insert(k, 1.0);
                    }
                    prev_active_overlays = ui.active_overlays.clone();
                    prev_occlusion_ids = std::mem::take(&mut ui.next_occlusion_ids);
                    prev_modal_active = next_modal_active;
                    let (next_blockers, next_spans) = ui.finalize_hit_surfaces();

                    // Sort window overlays by z-index and append them to ui.overlays
                    ui.window_overlays.sort_by(|(id_a, _), (id_b, _)| {
                        let z_a = ui.interaction_state.get(&zenthra_widgets::z_key(*id_a)).copied().unwrap_or(0.0);
                        let z_b = ui.interaction_state.get(&zenthra_widgets::z_key(*id_b)).copied().unwrap_or(0.0);
                        z_a.partial_cmp(&z_b).unwrap_or(std::cmp::Ordering::Equal)
                    });
                    for (_, cmds) in ui.window_overlays {
                        ui.overlays.extend(cmds);
                    }

                    focused_id = ui.focused_id;
                    active_drag = ui.active_drag;
                    active_widget_id = ui.active_widget_id;
                    if !ui_mouse_down {
                        active_widget_id = None;
                    }
                    needs_redraw |= ui.needs_redraw;
                    frame.request_redraw_at = ui.requested_redraw_at;
                    frame.window_actions = ui.window_actions.clone();
                    if !frame.window_actions.is_empty() {
                        ui_mouse_down = false;
                        active_widget_id = None;
                    }

                    let winit_cursor = match ui.cursor_icon {
                        zenthra_widgets::text::CursorIcon::Default => winit::window::CursorIcon::Default,
                        zenthra_widgets::text::CursorIcon::Text => winit::window::CursorIcon::Text,
                        zenthra_widgets::text::CursorIcon::Pointer => winit::window::CursorIcon::Pointer,
                        zenthra_widgets::text::CursorIcon::Crosshair => winit::window::CursorIcon::Crosshair,
                        zenthra_widgets::text::CursorIcon::ColResize => winit::window::CursorIcon::ColResize,
                        zenthra_widgets::text::CursorIcon::RowResize => winit::window::CursorIcon::RowResize,
                        zenthra_widgets::text::CursorIcon::Grab => winit::window::CursorIcon::Grab,
                        zenthra_widgets::text::CursorIcon::Grabbing => winit::window::CursorIcon::Grabbing,
                    };
                    frame.window.winit_window.set_cursor(winit_cursor);
                    
                    (next_blockers, next_spans, ui.draws, ui.overlays)
                };
                prev_blocking_surfaces = next_blockers;
                prev_paint_spans = next_spans;

                if zenthra_widgets::ui::take_transient_texture_prune() {
                    let mut live_sources: std::collections::HashSet<zenthra_core::ImageSource> =
                        std::collections::HashSet::new();
                    let mut live_stream_slots: std::collections::HashSet<u64> =
                        std::collections::HashSet::new();
                    for cmd in draws.iter().chain(overlays.iter()) {
                        if let DrawCommand::Image(id_cmd) = cmd {
                            if let zenthra_core::ImageSource::StreamRgba { slot_id, .. } =
                                &id_cmd.source
                            {
                                live_stream_slots.insert(*slot_id);
                            } else {
                                live_sources.insert(id_cmd.source.clone());
                            }
                        }
                    }
                    let keep_source = |src: &zenthra_core::ImageSource| -> bool {
                        matches!(src, zenthra_core::ImageSource::Bytes(_))
                            || live_sources.contains(src)
                    };
                    texture_cache.retain(|k, _| keep_source(k));
                    image_sizes.retain(|k, _| keep_source(k));
                    texture_lru.retain(|k| texture_cache.contains_key(k));
                    stream_textures.retain(|slot, _| live_stream_slots.contains(slot));
                    failed_textures.clear();
                }

                // Immediately load available local textures synchronously so continuous video/animation frames never drop
                for cmd in draws.iter().chain(overlays.iter()) {
                    if let DrawCommand::Image(id_cmd) = cmd {
                        if let zenthra_core::ImageSource::StreamRgba {
                            slot_id,
                            seq,
                            width,
                            height,
                            pixels,
                        } = &id_cmd.source
                        {
                            let safe_w = (*width).max(1);
                            let safe_h = (*height).max(1);
                            if let Some((tex, _bg, cw, ch, cached_seq)) = stream_textures.get_mut(slot_id) {
                                if *cw == safe_w && *ch == safe_h {
                                    if *cached_seq != *seq {
                                        zenthra_render::texture::update_raw_rgba_texture(
                                            queue, tex, pixels, safe_w, safe_h,
                                        );
                                        *cached_seq = *seq;
                                    }
                                    continue;
                                }
                            }
                            let (tex, bg, rw, rh) = zenthra_render::texture::create_raw_rgba_resources(
                                &device,
                                queue,
                                &ip.texture_bgl,
                                pixels,
                                safe_w,
                                safe_h,
                            );
                            stream_textures.insert(
                                *slot_id,
                                (tex, std::sync::Arc::new(bg), rw, rh, *seq),
                            );
                            image_sizes.insert(id_cmd.source.clone(), (rw, rh));
                            continue;
                        }
                        if !texture_cache.contains_key(&id_cmd.source) {
                            let sync_res = match &id_cmd.source {
                                zenthra_core::ImageSource::Path(p) => {
                                    std::fs::read(p).ok().and_then(|bytes| {
                                        zenthra_render::texture::create_texture_bind_group(&device, queue, &ip.texture_bgl, &bytes).ok()
                                    })
                                }
                                zenthra_core::ImageSource::Bytes(b) => {
                                    zenthra_render::texture::create_texture_bind_group(&device, queue, &ip.texture_bgl, b).ok()
                                }
                                zenthra_core::ImageSource::Rgba { width, height, pixels, .. } => {
                                    let (bg, w, h) = zenthra_render::texture::create_raw_rgba_bind_group(&device, queue, &ip.texture_bgl, pixels, *width, *height);
                                    Some((bg, w, h))
                                }
                                _ => None,
                            };
                            if let Some((bg, w, h)) = sync_res {
                                let full_count = texture_cache.keys().filter(|k| !matches!(k, zenthra_core::ImageSource::Thumbnail(_))).count();
                                if full_count >= 256 {
                                    if let Some(idx) = texture_lru.iter().position(|k| !matches!(k, zenthra_core::ImageSource::Thumbnail(_))) {
                                        if let Some(lru_key) = texture_lru.remove(idx) {
                                            texture_cache.remove(&lru_key);
                                            image_sizes.remove(&lru_key);
                                        }
                                    }
                                }
                                texture_cache.insert(id_cmd.source.clone(), (std::sync::Arc::new(bg), w, h));
                                image_sizes.insert(id_cmd.source.clone(), (w, h));
                                texture_lru.push_back(id_cmd.source.clone());
                                needs_redraw = true;
                            }
                        }
                    }
                }

                // ── Acquire surface + encoder ─────────────────────────────────
                let surface_texture = match frame.window.gpu.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(t)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated => {
                        let poll_mode = if cfg!(target_os = "android") {
                            wgpu::PollType::Poll
                        } else {
                            wgpu::PollType::wait_indefinitely()
                        };
                        let _ = device.poll(poll_mode);
                        frame.window.gpu.surface.configure(&device, config);
                        return true;
                    }
                    _ => return true,
                };
                let view = surface_texture.texture.create_view(&wgpu::TextureViewDescriptor::default());
                let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("Zenthra Frame") });

                let uses_offscreen_effects = draws.iter().chain(overlays.iter()).any(|c| {
                    matches!(
                        c,
                        DrawCommand::BackdropBlur(_) | DrawCommand::CustomPostProcess(_)
                    )
                });
                let scratch_opt = if uses_offscreen_effects {
                    let bp = blur_pipeline.get_or_insert_with(|| BlurPipeline::new(&device, config.format));
                    let needs_new = blur_scratch.as_ref().map_or(true, |s| s.needs_resize(width, height));
                    if needs_new {
                        blur_scratch = Some(BlurScratch::with_pipeline(&device, width, height, config.format, bp));
                    }
                    let s = blur_scratch.as_ref().unwrap();
                    s.begin_frame();
                    Some(s)
                } else {
                    None
                };
                let render_target_view = scratch_opt.map_or(&view, |s| &s.full_a_v);

                // ── PASS 1: CLEAR render target ────────────────────────────────
                let clear_color = if let Some(tint) = backdrop_tint {
                    let mut alpha = tint.a;
                    if let Some(op) = backdrop_opacity {
                        alpha = op;
                    } else if let Some(ref filter) = backdrop_filter {
                        for f in &filter.filters {
                            if let zenthra_core::Filter::Opacity(a) = f {
                                alpha = tint.a * a;
                            }
                        }
                    }
                    wgpu::Color {
                        r: tint.r as f64,
                        g: tint.g as f64,
                        b: tint.b as f64,
                        a: alpha as f64,
                    }
                } else if is_transparent {
                    wgpu::Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }
                } else {
                    wgpu::Color {
                        r: 0.06,
                        g: 0.06,
                        b: 0.08,
                        a: 1.0,
                    }
                };
                rp.prepare(&device, queue, width, height, &[]);

                let mut rect_pool_cursor: usize = 0;
                let mut image_pool_cursor: usize = 0;
                let mut target_cleared = false;

                enum UiPassOp {
                    Rects {
                        pool_idx: usize,
                        byte_len: u64,
                        count: u32,
                    },
                    Images {
                        pool_idx: usize,
                        bgs: Vec<std::sync::Arc<wgpu::BindGroup>>,
                    },
                    Text {
                        slot_idx: usize,
                        count: u32,
                    },
                }

                let mut pending_ops: Vec<UiPassOp> = Vec::new();
                let mut pending_rects: Vec<zenthra_render::RectInstance> = Vec::new();
                let mut pending_images: Vec<(&zenthra_widgets::ui::ImageDraw, zenthra_render::ImageInstance)> = Vec::new();
                let mut pending_texts: Vec<&zenthra_widgets::ui::TextDraw> = Vec::new();
                let mut pending_overlay_rects: Vec<zenthra_render::RectInstance> = Vec::new();

                let prepare_rects = |instances: &[zenthra_render::RectInstance],
                                     rect_pool: &mut Vec<(wgpu::Buffer, u64)>,
                                     pool_cursor: &mut usize,
                                     ops: &mut Vec<UiPassOp>| {
                    if instances.is_empty() {
                        return;
                    }
                    let bytes: &[u8] = bytemuck::cast_slice(instances);
                    let byte_len = bytes.len() as u64;
                    let needed = byte_len.max(256);
                    if *pool_cursor >= rect_pool.len() {
                        let cap = needed.next_power_of_two();
                        let buf = device.create_buffer(&wgpu::BufferDescriptor {
                            label: Some("Rect Batch Pooled"),
                            size: cap,
                            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                            mapped_at_creation: false,
                        });
                        rect_pool.push((buf, cap));
                    } else if rect_pool[*pool_cursor].1 < needed {
                        let cap = needed.next_power_of_two();
                        rect_pool[*pool_cursor] = (
                            device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("Rect Batch Pooled"),
                                size: cap,
                                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                mapped_at_creation: false,
                            }),
                            cap,
                        );
                    }
                    let pool_idx = *pool_cursor;
                    *pool_cursor += 1;
                    queue.write_buffer(&rect_pool[pool_idx].0, 0, bytes);
                    ops.push(UiPassOp::Rects {
                        pool_idx,
                        byte_len,
                        count: instances.len() as u32,
                    });
                };

                let commit_ops = |encoder: &mut wgpu::CommandEncoder,
                                  dst: &wgpu::TextureView,
                                  ops: &mut Vec<UiPassOp>,
                                  rect_pool: &[(wgpu::Buffer, u64)],
                                  image_pool: &[(wgpu::Buffer, u64)],
                                  engine: &Zentype,
                                  target_cleared: &mut bool| {
                    if ops.is_empty() && *target_cleared {
                        return;
                    }
                    let load_op = if *target_cleared {
                        wgpu::LoadOp::Load
                    } else {
                        *target_cleared = true;
                        wgpu::LoadOp::Clear(clear_color)
                    };
                    {
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Zenthra Unified UI Pass"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: dst,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: load_op,
                                    store: wgpu::StoreOp::Store,
                                },
                                depth_slice: None,
                            })],
                            depth_stencil_attachment: None,
                            timestamp_writes: None,
                            occlusion_query_set: None,
                            multiview_mask: None,
                        });
                        let inst_stride = std::mem::size_of::<zenthra_render::ImageInstance>() as u64;
                        for op in ops.iter() {
                            match op {
                                UiPassOp::Rects {
                                    pool_idx,
                                    byte_len,
                                    count,
                                } => {
                                    pass.set_pipeline(&rp.pipeline);
                                    pass.set_bind_group(0, &rp.uniform_bg, &[]);
                                    pass.set_vertex_buffer(0, rect_pool[*pool_idx].0.slice(0..*byte_len));
                                    pass.draw(0..6, 0..*count);
                                }
                                UiPassOp::Images { pool_idx, bgs } => {
                                    let buf = &image_pool[*pool_idx].0;
                                    for (idx, bg) in bgs.iter().enumerate() {
                                        let off = (idx as u64) * inst_stride;
                                        ip.draw_slice(&mut pass, bg, buf.slice(off..off + inst_stride), 1);
                                    }
                                }
                                UiPassOp::Text { slot_idx, count } => {
                                    engine.draw_slot(*slot_idx, *count, &mut pass);
                                }
                            }
                        }
                    }
                    ops.clear();
                };

                // Prepare accumulated Rect -> Image -> Text -> OverlayRect batches without ending RenderPass
                let prepare_batches = |pending_rects: &mut Vec<zenthra_render::RectInstance>,
                                       pending_images: &mut Vec<(&zenthra_widgets::ui::ImageDraw, zenthra_render::ImageInstance)>,
                                       pending_texts: &mut Vec<&zenthra_widgets::ui::TextDraw>,
                                       pending_overlay_rects: &mut Vec<zenthra_render::RectInstance>,
                                       rect_pool: &mut Vec<(wgpu::Buffer, u64)>,
                                       rect_cursor: &mut usize,
                                       image_pool: &mut Vec<(wgpu::Buffer, u64)>,
                                       image_cursor: &mut usize,
                                       engine: &mut Zentype,
                                       ops: &mut Vec<UiPassOp>| {
                    prepare_rects(pending_rects, rect_pool, rect_cursor, ops);
                    pending_rects.clear();

                    if !pending_images.is_empty() {
                        let inst_stride = std::mem::size_of::<zenthra_render::ImageInstance>() as u64;
                        let byte_len = (pending_images.len() as u64) * inst_stride;
                        let needed = byte_len.max(256);
                        if *image_cursor >= image_pool.len() {
                            let cap = needed.next_power_of_two();
                            let buf = device.create_buffer(&wgpu::BufferDescriptor {
                                label: Some("Image Batch Pooled"),
                                size: cap,
                                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                mapped_at_creation: false,
                            });
                            image_pool.push((buf, cap));
                        } else if image_pool[*image_cursor].1 < needed {
                            let cap = needed.next_power_of_two();
                            image_pool[*image_cursor] = (
                                device.create_buffer(&wgpu::BufferDescriptor {
                                    label: Some("Image Batch Pooled"),
                                    size: cap,
                                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                                    mapped_at_creation: false,
                                }),
                                cap,
                            );
                        }
                        let mut instances_cpu: Vec<zenthra_render::ImageInstance> =
                            Vec::with_capacity(pending_images.len());
                        let mut bgs: Vec<std::sync::Arc<wgpu::BindGroup>> =
                            Vec::with_capacity(pending_images.len());
                        for (id_cmd, inst) in pending_images.drain(..) {
                            let bg_opt = match &id_cmd.source {
                                zenthra_core::ImageSource::StreamRgba { slot_id, .. } => {
                                    stream_textures.get(slot_id).map(|e| std::sync::Arc::clone(&e.1))
                                }
                                other => texture_cache.get(other).map(|e| std::sync::Arc::clone(&e.0)),
                            };
                            if let Some(bg) = bg_opt {
                                instances_cpu.push(inst);
                                bgs.push(bg);
                            }
                        }
                        if !instances_cpu.is_empty() {
                            let pool_idx = *image_cursor;
                            *image_cursor += 1;
                            queue.write_buffer(
                                &image_pool[pool_idx].0,
                                0,
                                bytemuck::cast_slice(&instances_cpu),
                            );
                            ops.push(UiPassOp::Images { pool_idx, bgs });
                        }
                    }

                    if !pending_texts.is_empty() {
                        for td in pending_texts.drain(..) {
                            let mut opts = td.options.clone();
                            opts.scale_factor = sf;
                            opts.clip_rect = Some([td.clip[0]*sf, td.clip[1]*sf, td.clip[2]*sf, td.clip[3]*sf]);
                            engine.queue_text(queue, &td.text, td.pos, &opts);
                        }
                        if let Some((slot_idx, count)) = engine.prepare_slot_with_queue(queue) {
                            ops.push(UiPassOp::Text { slot_idx, count });
                        }
                    }

                    prepare_rects(pending_overlay_rects, rect_pool, rect_cursor, ops);
                    pending_overlay_rects.clear();
                };

                let text_overlaps_box = |rx: f32, ry: f32, rw: f32, rh: f32, pending_texts: &[&zenthra_widgets::ui::TextDraw]| -> bool {
                    pending_texts.iter().any(|td| {
                        if td.text.is_empty() || td.options.color.a <= 0.001 {
                            return false;
                        }
                        let cx = td.clip[0] * sf;
                        let cy = td.clip[1] * sf;
                        let cw = td.clip[2] * sf;
                        let ch = td.clip[3] * sf;
                        if cw <= 0.0 || ch <= 0.0 {
                            return false;
                        }
                        let tx = td.pos[0] * sf;
                        let ty = td.pos[1] * sf;
                        let font_sz = td.options.font_size * sf;
                        let est_w = td.text.chars().count() as f32 * font_sz * 0.6;
                        let max_w = td.options.max_width.map(|mw| mw * sf).unwrap_or(cw);
                        let text_w = est_w.min(max_w).min(cw.max(font_sz));
                        let text_h = (font_sz * 1.25).min(ch.max(font_sz));

                        let text_min_x = tx.max(cx);
                        let text_min_y = ty.max(cy);
                        let text_max_x = (tx + text_w).min(cx + cw);
                        let text_max_y = (ty + text_h).min(cy + ch);
                        if text_max_x <= text_min_x || text_max_y <= text_min_y {
                            return false;
                        }
                        rx < text_max_x && (rx + rw) > text_min_x && ry < text_max_y && (ry + rh) > text_min_y
                    })
                };

                {
                    let encoder = &mut encoder;
                    let dst = render_target_view;
                    for cmds in [draws.as_slice(), overlays.as_slice()] {
                    for cmd in cmds {
                        match cmd {
                            DrawCommand::Rect(rd) => {
                                let mut inst = rd.instance;
                                inst.pos[0] *= sf; inst.pos[1] *= sf;
                                inst.size[0] *= sf; inst.size[1] *= sf;
                                inst.radius[0] *= sf; inst.radius[1] *= sf;
                                inst.radius[2] *= sf; inst.radius[3] *= sf;
                                inst.border_width *= sf;
                                inst.shadow_offset[0] *= sf; inst.shadow_offset[1] *= sf;
                                inst.shadow_blur *= sf;
                                inst.clip_rect[0] *= sf; inst.clip_rect[1] *= sf;
                                inst.clip_rect[2] *= sf; inst.clip_rect[3] *= sf;

                                let is_visible = inst.color[3] > 0.001
                                    || (inst.border_width > 0.0 && inst.border_color[3] > 0.001)
                                    || (inst.shadow_blur > 0.0 && inst.shadow_color[3] > 0.001);

                                if is_visible && !pending_texts.is_empty()
                                    && text_overlaps_box(inst.pos[0], inst.pos[1], inst.size[0], inst.size[1], &pending_texts)
                                {
                                    prepare_batches(
                                        &mut pending_rects, &mut pending_images,
                                        &mut pending_texts, &mut pending_overlay_rects,
                                        &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                        &mut image_vbuf_pool, &mut image_pool_cursor,
                                        engine, &mut pending_ops,
                                    );
                                }

                                pending_rects.push(inst);
                            }
                            DrawCommand::Image(id_cmd) => {
                                if let zenthra_core::ImageSource::StreamRgba { slot_id, .. } = &id_cmd.source {
                                    if stream_textures.contains_key(slot_id) {
                                        let mut inst = id_cmd.instance;
                                        inst.pos[0] *= sf; inst.pos[1] *= sf;
                                        inst.size[0] *= sf; inst.size[1] *= sf;
                                        inst.radius[0] *= sf; inst.radius[1] *= sf;
                                        inst.radius[2] *= sf; inst.radius[3] *= sf;
                                        inst.border_width *= sf;
                                        inst.shadow_offset[0] *= sf; inst.shadow_offset[1] *= sf;
                                        inst.shadow_blur *= sf;
                                        inst.clip_rect[0] *= sf; inst.clip_rect[1] *= sf;
                                        inst.clip_rect[2] *= sf; inst.clip_rect[3] *= sf;

                                        if !pending_texts.is_empty()
                                            && text_overlaps_box(inst.pos[0], inst.pos[1], inst.size[0], inst.size[1], &pending_texts)
                                        {
                                            prepare_batches(
                                                &mut pending_rects, &mut pending_images,
                                                &mut pending_texts, &mut pending_overlay_rects,
                                                &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                                &mut image_vbuf_pool, &mut image_pool_cursor,
                                                engine, &mut pending_ops,
                                            );
                                        }
                                        pending_images.push((id_cmd, inst));
                                    }
                                    continue;
                                }
                                // Kick off bounded async load if needed (cap concurrent decoders for mobile smoothness)
                                if !texture_cache.contains_key(&id_cmd.source) {
                                    if !loading_textures.contains(&id_cmd.source)
                                        && !failed_textures.contains(&id_cmd.source)
                                        && active_tex_loads.load(std::sync::atomic::Ordering::Relaxed) < 3
                                    {
                                        loading_textures.insert(id_cmd.source.clone());
                                        active_tex_loads.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                        let tx2 = tx.clone();
                                        let device2 = device.clone();
                                        let queue2 = frame.window.gpu.queue.clone();
                                        let bgl2 = ip.texture_bgl.clone();
                                        let source2 = id_cmd.source.clone();
                                        let winit2 = frame.window.winit_window.clone();
                                        let loads_counter = std::sync::Arc::clone(&active_tex_loads);
                                        let spawn_gpu_gen = cur_gpu_gen;
                                        std::thread::spawn(move || {
                                            let result = match &source2 {
                                                zenthra_core::ImageSource::Path(p) => {
                                                    std::fs::read(p).map_err(|e| format!("{e:?}")).and_then(|bytes|
                                                        zenthra_render::texture::create_texture_bind_group(&device2, &queue2, &bgl2, &bytes).map_err(|e| format!("{e:?}")))
                                                }
                                                zenthra_core::ImageSource::Thumbnail(p) => {
                                                    std::fs::read(p).map_err(|e| format!("{e:?}")).and_then(|bytes|
                                                        zenthra_render::texture::create_texture_bind_group_thumbnail(&device2, &queue2, &bgl2, &bytes, 240).map_err(|e| format!("{e:?}")))
                                                }
                                                zenthra_core::ImageSource::Bytes(b) => {
                                                    zenthra_render::texture::create_texture_bind_group(&device2, &queue2, &bgl2, b).map_err(|e| format!("{e:?}"))
                                                }
                                                zenthra_core::ImageSource::Rgba { width, height, pixels, .. } => {
                                                    let (bg, w, h) = zenthra_render::texture::create_raw_rgba_bind_group(&device2, &queue2, &bgl2, pixels, *width, *height);
                                                    Ok((bg, w, h))
                                                }
                                                zenthra_core::ImageSource::StreamRgba { width, height, pixels, .. } => {
                                                    let (bg, w, h) = zenthra_render::texture::create_raw_rgba_bind_group(&device2, &queue2, &bgl2, pixels, *width, *height);
                                                    Ok((bg, w, h))
                                                }
                                            };
                                            loads_counter.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                                            let _ = tx2.send((spawn_gpu_gen, source2, result));
                                            winit2.request_redraw();
                                        });
                                    } else if !texture_cache.contains_key(&id_cmd.source)
                                        && !failed_textures.contains(&id_cmd.source)
                                    {
                                        // Queue next batch cleanly on next frame once current 3 complete
                                        needs_redraw = true;
                                    }
                                } else {
                                    if let Some(pos) = texture_lru.iter().position(|x| *x == id_cmd.source) {
                                        texture_lru.remove(pos);
                                    }
                                    texture_lru.push_back(id_cmd.source.clone());
                                    if texture_cache.contains_key(&id_cmd.source) {
                                        let mut inst = id_cmd.instance;
                                         inst.pos[0] *= sf; inst.pos[1] *= sf;
                                         inst.size[0] *= sf; inst.size[1] *= sf;
                                         inst.radius[0] *= sf; inst.radius[1] *= sf;
                                         inst.radius[2] *= sf; inst.radius[3] *= sf;
                                         inst.border_width *= sf;
                                         inst.shadow_offset[0] *= sf; inst.shadow_offset[1] *= sf;
                                         inst.shadow_blur *= sf;
                                         inst.clip_rect[0] *= sf; inst.clip_rect[1] *= sf;
                                         inst.clip_rect[2] *= sf; inst.clip_rect[3] *= sf;

                                         if !pending_texts.is_empty()
                                             && text_overlaps_box(inst.pos[0], inst.pos[1], inst.size[0], inst.size[1], &pending_texts)
                                         {
                                             prepare_batches(
                                                 &mut pending_rects, &mut pending_images,
                                                 &mut pending_texts, &mut pending_overlay_rects,
                                                 &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                                 &mut image_vbuf_pool, &mut image_pool_cursor,
                                                 engine, &mut pending_ops,
                                             );
                                         }

                                         pending_images.push((id_cmd, inst));
                                     }
                                 }
                             }
                            DrawCommand::Text(td) => {
                                pending_texts.push(td);
                            }
                            DrawCommand::OverlayRect(od) => {
                                let inst = zenthra_render::RectInstance {
                                    pos: [od.x * sf, od.y * sf],
                                    size: [od.width * sf, od.height * sf],
                                    color: od.color.to_array(),
                                    clip_rect: [od.clip[0]*sf, od.clip[1]*sf, od.clip[2]*sf, od.clip[3]*sf],
                                    ..Default::default()
                                };
                                pending_overlay_rects.push(inst);
                            }
                            DrawCommand::BackdropBlur(bd) => {
                                let Some(scratch) = scratch_opt else {
                                    continue;
                                };
                                let bp = blur_pipeline.get_or_insert_with(|| BlurPipeline::new(&device, config.format));
                                let blitp = blit_pipeline.get_or_insert_with(|| BlitPipeline::new(&device, config.format));
                                prepare_batches(
                                    &mut pending_rects, &mut pending_images,
                                    &mut pending_texts, &mut pending_overlay_rects,
                                    &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                    &mut image_vbuf_pool, &mut image_pool_cursor,
                                    engine, &mut pending_ops,
                                );
                                commit_ops(
                                    encoder, dst, &mut pending_ops,
                                    &rect_vbuf_pool, &image_vbuf_pool,
                                    engine, &mut target_cleared,
                                );

                                // ── Execute cached Kawase pass: full_a → mips[0] ──
                                let blurred_view = run_kawase_backdrop(
                                    bp, scratch, &device, queue, encoder,
                                    &scratch.full_a_v,
                                    bd.blur_radius * sf,
                                );

                                // ── Composite blurred region onto full_a ──────
                                let rect_pos = [bd.x * sf, bd.y * sf];
                                let rect_size = [bd.width * sf, bd.height * sf];
                                let radius = [
                                    bd.radius[0] * sf,
                                    bd.radius[1] * sf,
                                    bd.radius[2] * sf,
                                    bd.radius[3] * sf,
                                ];
                                let btype_val = match bd.blur_type {
                                    zenthra_core::style::blur::Type::Normal => 0.0,
                                    zenthra_core::style::blur::Type::Frosted => 1.0,
                                    zenthra_core::style::blur::Type::Glassmorphism => 2.0,
                                    zenthra_core::style::blur::Type::OpaqueGlass => 3.0,
                                };
                                blitp.blit_to_clipped(
                                    &device, encoder,
                                    blurred_view,
                                    dst,
                                    rect_pos,
                                    rect_size,
                                    radius,
                                    scratch.width,
                                    scratch.height,
                                    bd.brightness,
                                    bd.saturation,
                                    bd.contrast,
                                    btype_val,
                                    bd.opacity,
                                );
                            }
                            DrawCommand::CustomPostProcess(cp) => {
                                let Some(scratch) = scratch_opt else {
                                    continue;
                                };
                                let bp = blur_pipeline.get_or_insert_with(|| BlurPipeline::new(&device, config.format));
                                let blitp = blit_pipeline.get_or_insert_with(|| BlitPipeline::new(&device, config.format));
                                // ── Flush everything drawn so far ─────────────
                                prepare_batches(
                                    &mut pending_rects, &mut pending_images,
                                    &mut pending_texts, &mut pending_overlay_rects,
                                    &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                    &mut image_vbuf_pool, &mut image_pool_cursor,
                                    engine, &mut pending_ops,
                                );
                                commit_ops(
                                    encoder, dst, &mut pending_ops,
                                    &rect_vbuf_pool, &image_vbuf_pool,
                                    engine, &mut target_cleared,
                                );

                                // ── If blur_radius > 0.0, run Kawase blur ────
                                let src_view = if cp.blur_radius > 0.0 {
                                    run_kawase_blur(
                                        bp, scratch, &device, encoder,
                                        &scratch.full_a_v,
                                        &scratch.full_b_v,
                                        cp.blur_radius * sf,
                                    );
                                    &scratch.full_b_v
                                } else {
                                     // Copy full_a to full_b so we sample from full_b and write to full_a (avoiding conflicting usages)
                                     encoder.copy_texture_to_texture(
                                         wgpu::TexelCopyTextureInfo {
                                             texture: &scratch.full_a,
                                             mip_level: 0,
                                             origin: wgpu::Origin3d::ZERO,
                                             aspect: wgpu::TextureAspect::All,
                                         },
                                         wgpu::TexelCopyTextureInfo {
                                             texture: &scratch.full_b,
                                             mip_level: 0,
                                             origin: wgpu::Origin3d::ZERO,
                                             aspect: wgpu::TextureAspect::All,
                                         },
                                         wgpu::Extent3d {
                                             width: scratch.width,
                                             height: scratch.height,
                                             depth_or_array_layers: 1,
                                         },
                                     );
                                     &scratch.full_b_v
                                 };

                                 // ── Compile custom shader if needed ───────────
                                 let shader_src = custom_shaders_map.get(cp.shader_id).copied();
                                 if let Some(src) = shader_src {
                                     let pipeline = custom_pipelines.entry(cp.shader_id).or_insert_with(|| {
                                         let vs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                                             label: Some("Custom PostProcess VS"),
                                             source: wgpu::ShaderSource::Wgsl(std::borrow::Cow::Borrowed(
                                                 r#"
                                                 struct BackdropUniforms {
                                                     radius: vec4<f32>,
                                                     rect_pos: vec2<f32>,
                                                     rect_size: vec2<f32>,
                                                     screen_size: vec2<f32>,
                                                     time: f32,
                                                     brightness: f32,
                                                     saturation: f32,
                                                     contrast: f32,
                                                     blur_type: f32,
                                                     opacity: f32,
                                                     padding: vec2<f32>,
                                                     _end_padding: vec2<f32>,
                                                 }

                                                 @group(1) @binding(0) var<uniform> u: BackdropUniforms;

                                                 struct BackdropVsOut {
                                                     @builtin(position) pos: vec4<f32>,
                                                     @location(0)       uv:  vec2<f32>,
                                                     @location(1)       local_pos: vec2<f32>,
                                                     @location(2)       half_size: vec2<f32>,
                                                     @location(3)       radius: vec4<f32>,
                                                 }

                                                 @vertex
                                                 fn vs_backdrop(@builtin(vertex_index) vi: u32) -> BackdropVsOut {
                                                     var quad = array<vec2<f32>, 6>(
                                                         vec2<f32>(0.0, 0.0),
                                                         vec2<f32>(1.0, 0.0),
                                                         vec2<f32>(0.0, 1.0),
                                                         vec2<f32>(0.0, 1.0),
                                                         vec2<f32>(1.0, 0.0),
                                                         vec2<f32>(1.0, 1.0),
                                                     );
                                                     let corner = quad[vi];
                                                     let pixel_pos = u.rect_pos + corner * u.rect_size;

                                                     let clip_x = (pixel_pos.x / u.screen_size.x) * 2.0 - 1.0;
                                                     let clip_y = 1.0 - (pixel_pos.y / u.screen_size.y) * 2.0;

                                                     var out: BackdropVsOut;
                                                     out.pos = vec4<f32>(clip_x, clip_y, 0.0, 1.0);
                                                     out.uv  = pixel_pos / u.screen_size;
                                                     out.half_size = u.rect_size * 0.5;
                                                     out.local_pos = pixel_pos - (u.rect_pos + out.half_size);
                                                     out.radius = u.radius;
                                                     return out;
                                                 }
                                                 "#
                                             )),
                                         });
                                        let fs_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                                            label: Some(cp.shader_id),
                                            source: wgpu::ShaderSource::Wgsl(src.into()),
                                        });

                                        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                                            label: Some("Custom PostProcess Pipeline Layout"),
                                            bind_group_layouts: &[Some(&blitp.bgl), Some(&blitp.backdrop_bgl)],
                                            immediate_size: 0,
                                        });

                                        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                                            label: Some(cp.shader_id),
                                            layout: Some(&layout),
                                            vertex: wgpu::VertexState {
                                                module: &vs_module,
                                                entry_point: Some("vs_backdrop"),
                                                buffers: &[],
                                                compilation_options: Default::default(),
                                            },
                                            fragment: Some(wgpu::FragmentState {
                                                module: &fs_module,
                                                entry_point: Some("fs_main"),
                                                targets: &[Some(wgpu::ColorTargetState {
                                                    format: config.format,
                                                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                                                    write_mask: wgpu::ColorWrites::ALL,
                                                })],
                                                compilation_options: Default::default(),
                                            }),
                                            primitive: wgpu::PrimitiveState::default(),
                                            depth_stencil: None,
                                            multisample: wgpu::MultisampleState::default(),
                                            multiview_mask: None,
                                            cache: None,
                                        })
                                    });

                                    // ── Composite with custom shader ─────────────
                                    let rect_pos = [cp.x * sf, cp.y * sf];
                                    let rect_size = [cp.width * sf, cp.height * sf];
                                    let radius = [
                                        cp.radius[0] * sf,
                                        cp.radius[1] * sf,
                                        cp.radius[2] * sf,
                                        cp.radius[3] * sf,
                                    ];

                                    // Render pass setup (same as blit_to_clipped but using custom pipeline)
                                    use wgpu::util::DeviceExt;
                                    let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                                        label: Some("Custom Blit Clipped BG"),
                                        layout: &blitp.bgl,
                                        entries: &[
                                            wgpu::BindGroupEntry {
                                                binding: 0,
                                                resource: wgpu::BindingResource::TextureView(src_view),
                                            },
                                            wgpu::BindGroupEntry {
                                                binding: 1,
                                                resource: wgpu::BindingResource::Sampler(&blitp.sampler),
                                            },
                                        ],
                                    });

                                    let uniforms = zenthra_render::BackdropUniforms {
                                         radius,
                                         rect_pos,
                                         rect_size,
                                         screen_size: [scratch.width as f32, scratch.height as f32],
                                         time: elapsed,
                                         brightness: cp.params[1],
                                         saturation: cp.params[2],
                                         contrast: cp.params[3],
                                         blur_type: cp.params[0],
                                         opacity: cp.params[4],
                                         padding: [cp.params[5], cp.params[6]],
                                         _end_padding: [cp.params[7], 0.0],
                                    };

                                    let uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                                        label: Some("Custom Blit Uniform Buffer"),
                                        contents: bytemuck::bytes_of(&uniforms),
                                        usage: wgpu::BufferUsages::UNIFORM,
                                    });

                                    let uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                                        label: Some("Custom Blit Uniform BG"),
                                        layout: &blitp.backdrop_bgl,
                                        entries: &[
                                            wgpu::BindGroupEntry {
                                                binding: 0,
                                                resource: uniform_buf.as_entire_binding(),
                                            },
                                        ],
                                    });

                                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                                        label: Some("Custom Blit Clipped Pass"),
                                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                            view: dst,
                                            resolve_target: None,
                                            ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
                                            depth_slice: None,
                                        })],
                                        depth_stencil_attachment: None,
                                        timestamp_writes: None,
                                        occlusion_query_set: None,
                                        multiview_mask: None,
                                    });

                                    pass.set_pipeline(pipeline);
                                    pass.set_bind_group(0, &bg, &[]);
                                    pass.set_bind_group(1, &uniform_bg, &[]);
                                    pass.draw(0..6, 0..1);
                                }
                            }
                            DrawCommand::CustomRender(cr) => {
                                prepare_batches(
                                    &mut pending_rects, &mut pending_images,
                                    &mut pending_texts, &mut pending_overlay_rects,
                                    &mut rect_vbuf_pool, &mut rect_pool_cursor,
                                    &mut image_vbuf_pool, &mut image_pool_cursor,
                                    engine, &mut pending_ops,
                                );
                                commit_ops(
                                    encoder, dst, &mut pending_ops,
                                    &rect_vbuf_pool, &image_vbuf_pool,
                                    engine, &mut target_cleared,
                                );
                                if let Some(hook) = custom_renderers_map.get_mut(cr.renderer_id) {
                                    let vx = cr.rect[0] * sf;
                                    let vy = cr.rect[1] * sf;
                                    let vw = (cr.rect[2] * sf).max(1.0);
                                    let vh = (cr.rect[3] * sf).max(1.0);
                                    let sx0 = (cr.clip_rect[0] * sf).max(0.0).floor() as u32;
                                    let sy0 = (cr.clip_rect[1] * sf).max(0.0).floor() as u32;
                                    let sx1 = ((cr.clip_rect[0] + cr.clip_rect[2]) * sf)
                                        .min(width as f32)
                                        .ceil() as u32;
                                    let sy1 = ((cr.clip_rect[1] + cr.clip_rect[3]) * sf)
                                        .min(height as f32)
                                        .ceil() as u32;
                                    let sw = sx1.saturating_sub(sx0);
                                    let sh = sy1.saturating_sub(sy0);
                                    if sw > 0 && sh > 0 {
                                        hook(CustomRenderContext {
                                            device: &device,
                                            queue,
                                            encoder,
                                            target_view: dst,
                                            target_format: config.format,
                                            target_width: width,
                                            target_height: height,
                                            viewport_px: [vx, vy, vw, vh],
                                            scissor_px: [
                                                sx0.min(width),
                                                sy0.min(height),
                                                sw,
                                                sh,
                                            ],
                                            scale_factor: sf,
                                            elapsed_s: elapsed,
                                            gpu_generation: cur_gpu_gen,
                                            payload: cr.payload.as_ref(),
                                        });
                                    }
                                }
                            }
                        }
                    }

                    prepare_batches(
                        &mut pending_rects, &mut pending_images,
                        &mut pending_texts, &mut pending_overlay_rects,
                        &mut rect_vbuf_pool, &mut rect_pool_cursor,
                        &mut image_vbuf_pool, &mut image_pool_cursor,
                        engine, &mut pending_ops,
                    );
                }
                    commit_ops(
                        encoder,
                        dst,
                        &mut pending_ops,
                        &rect_vbuf_pool,
                        &image_vbuf_pool,
                        engine,
                        &mut target_cleared,
                    );
                }

                if let Some(s) = scratch_opt {
                    let blitp = blit_pipeline.get_or_insert_with(|| BlitPipeline::new(&device, config.format));
                    blitp.blit_to(
                        &device, &mut encoder,
                        &s.full_a_v,
                        &view,
                        wgpu::LoadOp::Clear(clear_color),
                    );
                }

                queue.submit(std::iter::once(encoder.finish()));
                surface_texture.present();
                zenthra_render::gpu::mark_first_frame_presented();
            }

            // Swap layout caches for next frame
            layout_cache = next_layout_cache;
            screen_layout_cache = next_screen_layout_cache;
            widget_window_map = next_widget_window_map;

            {
                let mut s = render_move_state.borrow_mut();
                if !ui_mouse_down && active_drag.is_none() {
                    s.screen_rects.clear();
                    s.screen_rects.extend(screen_layout_cache.values().copied());
                }
                s.last_rendered_mouse = Some(mouse_pos);
                s.has_active_drag = active_drag.is_some();
                s.is_mouse_down = ui_mouse_down;
                s.scale_factor = sf;
            }

            needs_redraw
        });
        self
    }

    pub fn run(self) {
        let event_loop = winit::event_loop::EventLoop::new().unwrap();
        self.run_with_event_loop(event_loop);
    }

    pub fn run_with_event_loop(self, event_loop: winit::event_loop::EventLoop<()>) {
        let proxy = event_loop.create_proxy();
        let proxy_wake = event_loop.create_proxy();
        let proxy_fonts = event_loop.create_proxy();
        zenthra_widgets::ui::register_window_redraw_waker(std::sync::Arc::new(move || {
            let _ = proxy_wake.send_event(());
        }));
        zenthra_text::defaults::cosmic_font::register_fonts_updated_waker(std::sync::Arc::new(
            move || {
                let _ = proxy_fonts.send_event(());
            },
        ));
        zenthra_state::on_state_change(move || {
            let _ = proxy.send_event(());
        });
        self.platform.run_with_event_loop(event_loop);
    }
}
