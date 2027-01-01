use crate::event::PlatformEvent;
use crate::window::Window;
use winit::{
    application::ApplicationHandler,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, EventLoop},
    window::WindowId,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowAction {
    Drag,
    Minimize,
    Maximize,
    Close,
    SetBlur(bool),
    SetAlwaysOnTop(bool),
    SetSize(u32, u32),
    SetPosition(i32, i32),
    SetCursorHitTest(bool),
    SetImeAllowed(bool),
    SetImeCursorArea { x: f32, y: f32, w: f32, h: f32 },
}

pub struct Frame<'a> {
    pub window: &'a mut Window,
    pub events: &'a [PlatformEvent],
    pub request_redraw_at: Option<std::time::Instant>,
    pub window_actions: Vec<WindowAction>,
}

impl<'a> Frame<'a> {
    pub fn width(&self) -> u32 {
        self.window.width()
    }
    pub fn height(&self) -> u32 {
        self.window.height()
    }
    pub fn scale_factor(&self) -> f64 {
        self.window.scale_factor()
    }
}

pub struct App {
    title: String,
    width: u32,
    height: u32,
    decorations: bool,
    transparent: bool,
    blur: bool,
    app_id: Option<String>,
    icon: Option<winit::window::Icon>,
    draw_fn: Option<Box<dyn FnMut(&mut Frame) -> bool + 'static>>,
    cursor_filter: Option<Box<dyn FnMut(f64, f64) -> bool + 'static>>,
}

impl App {
    pub fn new() -> Self {
        Self {
            title: "Zenthra".to_string(),
            width: 800,
            height: 600,
            decorations: true,
            transparent: false,
            blur: false,
            app_id: None,
            icon: None,
            draw_fn: None,
            cursor_filter: None,
        }
    }

    pub fn title(mut self, t: &str) -> Self {
        self.title = t.to_string();
        self
    }

    pub fn app_id(mut self, id: impl Into<String>) -> Self {
        self.app_id = Some(id.into());
        self
    }

    pub fn icon(mut self, icon: winit::window::Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn icon_from_rgba(
        mut self,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<Self, winit::window::BadIcon> {
        let icon = winit::window::Icon::from_rgba(rgba, width, height)?;
        self.icon = Some(icon);
        Ok(self)
    }

    pub fn size(mut self, w: u32, h: u32) -> Self {
        self.width = w;
        self.height = h;
        self
    }

    pub fn decorations(mut self, dec: bool) -> Self {
        self.decorations = dec;
        self
    }

    pub fn transparent(mut self, trans: bool) -> Self {
        self.transparent = trans;
        self
    }

    pub fn blur(mut self, blur: bool) -> Self {
        self.blur = blur;
        self
    }

    pub fn is_transparent(&self) -> bool {
        self.transparent
    }

    pub fn has_blur(&self) -> bool {
        self.blur
    }

    pub fn with_ui<F>(mut self, f: F) -> Self
    where
        F: FnMut(&mut Frame) -> bool + 'static,
    {
        self.draw_fn = Some(Box::new(f));
        self
    }

    pub fn with_cursor_filter<F>(mut self, f: F) -> Self
    where
        F: FnMut(f64, f64) -> bool + 'static,
    {
        self.cursor_filter = Some(Box::new(f));
        self
    }

    pub fn run(self) {
        let event_loop = EventLoop::new().unwrap();
        self.run_with_event_loop(event_loop);
    }

    pub fn run_with_event_loop(self, event_loop: EventLoop<()>) {
        let mut runner = AppRunner {
            title: self.title,
            width: self.width,
            height: self.height,
            decorations: self.decorations,
            transparent: self.transparent,
            blur: self.blur,
            app_id: self.app_id,
            icon: self.icon,
            draw_fn: self.draw_fn,
            cursor_filter: self.cursor_filter,
            window: None,
            pending_events: Vec::new(),
            next_wakeup: None,
            active_touch_id: None,
            touch_start_pos: None,
            touch_last_pos: None,
            touch_is_scroll: false,
            touch_points: std::collections::HashMap::new(),
            pinch_dist: None,
            pinch_angle: None,
            pinch_last_center: None,
            in_pinch: false,
            last_touch_move_time: None,
            touch_velocity: (0.0, 0.0),
            fling_velocity: None,
            fling_last_time: None,
        };
        if let Err(err) = event_loop.run_app(&mut runner) {
            match err {
                winit::error::EventLoopError::ExitFailure(0) => {}
                winit::error::EventLoopError::ExitFailure(code) => {
                    log::debug!("Event loop exited with code: {code}");
                }
                other => {
                    log::error!("Event loop error: {other}");
                }
            }
        }
    }
}

struct AppRunner {
    title: String,
    width: u32,
    height: u32,
    decorations: bool,
    transparent: bool,
    blur: bool,
    app_id: Option<String>,
    icon: Option<winit::window::Icon>,
    draw_fn: Option<Box<dyn FnMut(&mut Frame) -> bool + 'static>>,
    cursor_filter: Option<Box<dyn FnMut(f64, f64) -> bool + 'static>>,
    window: Option<Window>,
    pending_events: Vec<PlatformEvent>,
    next_wakeup: Option<std::time::Instant>,
    active_touch_id: Option<u64>,
    touch_start_pos: Option<(f64, f64)>,
    touch_last_pos: Option<(f64, f64)>,
    touch_is_scroll: bool,
    touch_points: std::collections::HashMap<u64, (f64, f64)>,
    pinch_dist: Option<f64>,
    pinch_angle: Option<f64>,
    pinch_last_center: Option<(f64, f64)>,
    in_pinch: bool,
    last_touch_move_time: Option<std::time::Instant>,
    touch_velocity: (f32, f32),
    fling_velocity: Option<(f32, f32)>,
    fling_last_time: Option<std::time::Instant>,
}

impl AppRunner {
    fn render(&mut self, event_loop: &ActiveEventLoop) {
        let Some(window) = &mut self.window else {
            return;
        };

        let mut needs_redraw = false;

        if let Some((mut vx, mut vy)) = self.fling_velocity {
            let now = std::time::Instant::now();
            let dt = self
                .fling_last_time
                .map(|t| (now - t).as_secs_f32())
                .unwrap_or(1.0 / 60.0)
                .clamp(0.001, 0.05);
            self.fling_last_time = Some(now);
            let step_x = vx * dt;
            let step_y = vy * dt;
            if step_x.abs() > 0.05 || step_y.abs() > 0.05 {
                self.pending_events.push(PlatformEvent::TouchScroll {
                    delta_x: step_x,
                    delta_y: step_y,
                });
            }
            let decay = (-5.5 * dt).exp();
            vx *= decay;
            vy *= decay;
            if (vx * vx + vy * vy).sqrt() < 25.0 {
                self.fling_velocity = None;
                self.fling_last_time = None;
            } else {
                self.fling_velocity = Some((vx, vy));
                needs_redraw = true;
            }
        }

        let mut request_redraw_at = None;
        let mut actions = Vec::new();
        if let Some(draw_fn) = &mut self.draw_fn {
            let mut frame = Frame {
                window,
                events: &self.pending_events,
                request_redraw_at: None,
                window_actions: Vec::new(),
            };
            let user_needs_redraw = draw_fn(&mut frame);
            needs_redraw = needs_redraw || user_needs_redraw;
            request_redraw_at = frame.request_redraw_at;
            actions = frame.window_actions;
        }
        self.pending_events.clear();

        self.next_wakeup = request_redraw_at;

        let mut should_close = false;
        for action in actions {
            match action {
                WindowAction::Drag => {
                    let _ = window.winit_window.drag_window();
                }
                WindowAction::Minimize => {
                    window.winit_window.set_minimized(true);
                }
                WindowAction::Maximize => {
                    let is_max = window.winit_window.is_maximized();
                    window.winit_window.set_maximized(!is_max);
                }
                WindowAction::Close => {
                    should_close = true;
                }
                WindowAction::SetBlur(blur) => {
                    window.set_blur(blur);
                }
                WindowAction::SetAlwaysOnTop(on_top) => {
                    let level = if on_top {
                        winit::window::WindowLevel::AlwaysOnTop
                    } else {
                        winit::window::WindowLevel::Normal
                    };
                    window.winit_window.set_window_level(level);
                }
                WindowAction::SetSize(w, h) => {
                    window.winit_window.set_fullscreen(None);
                    window.winit_window.set_maximized(false);
                    let _ = window
                        .winit_window
                        .request_inner_size(winit::dpi::LogicalSize::new(w, h));
                }
                WindowAction::SetPosition(x, y) => {
                    window
                        .winit_window
                        .set_outer_position(winit::dpi::LogicalPosition::new(x, y));
                }
                WindowAction::SetCursorHitTest(hittest) => {
                    let _ = window.winit_window.set_cursor_hittest(hittest);
                }
                WindowAction::SetImeAllowed(allowed) => {
                    window.winit_window.set_ime_allowed(allowed);
                }
                WindowAction::SetImeCursorArea { x, y, w, h } => {
                    window.winit_window.set_ime_cursor_area(
                        winit::dpi::LogicalPosition::new(x, y),
                        winit::dpi::LogicalSize::new(w.max(1.0), h.max(1.0)),
                    );
                }
            }
        }

        if should_close {
            self.window = None;
            event_loop.exit();
            return;
        }

        if needs_redraw {
            window.request_redraw();
        }
    }
}

impl ApplicationHandler for AppRunner {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            let window = pollster::block_on(Window::new(
                event_loop,
                &self.title,
                self.width,
                self.height,
                self.decorations,
                self.transparent,
                self.transparent && self.blur,
                self.app_id.as_deref(),
                self.icon.clone(),
            ));
            window.request_redraw();
            self.window = Some(window);
        }
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        #[cfg(target_os = "android")]
        {
            // On Android, ANativeWindow is destroyed when the activity pauses/stops.
            // Drop window & surface so it can be cleanly recreated upon resume.
            self.window = None;
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                self.window = None;
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(w) = &mut self.window {
                    w.resize(size);
                    w.request_redraw();
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(PlatformEvent::MouseMoved { x, y }) = self.pending_events.last_mut() {
                    *x = position.x;
                    *y = position.y;
                } else {
                    self.pending_events.push(PlatformEvent::MouseMoved {
                        x: position.x,
                        y: position.y,
                    });
                }
                let needs_redraw = if let Some(filter) = &mut self.cursor_filter {
                    filter(position.x, position.y)
                } else {
                    true
                };
                if needs_redraw {
                    if let Some(w) = &mut self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::MouseInput { button, state, .. } => {
                self.pending_events
                    .push(PlatformEvent::MouseButton { button, state });
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (x, y) = match delta {
                    winit::event::MouseScrollDelta::LineDelta(x, y) => (x * 38.0, y * 38.0),
                    winit::event::MouseScrollDelta::PixelDelta(pos) => (pos.x as f32, pos.y as f32),
                };
                self.pending_events.push(PlatformEvent::MouseWheel {
                    delta_x: x,
                    delta_y: y,
                });
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Touch(touch) => {
                // Multi-touch tracking for pinch-to-zoom gestures (isolates 2-finger pinch from 1-finger drag)
                match touch.phase {
                    winit::event::TouchPhase::Started => {
                        self.touch_points
                            .insert(touch.id, (touch.location.x, touch.location.y));
                        if self.touch_points.len() >= 2 {
                            let mut pts: Vec<(u64, (f64, f64))> = self
                                .touch_points
                                .iter()
                                .map(|(&id, &p)| (id, p))
                                .collect();
                            pts.sort_by_key(|&(id, _)| id);
                            let p0 = pts[0].1;
                            let p1 = pts[1].1;
                            self.pinch_dist = Some((p0.0 - p1.0).hypot(p0.1 - p1.1));
                            self.pinch_angle = Some((p1.1 - p0.1).atan2(p1.0 - p0.0));
                            self.pinch_last_center =
                                Some(((p0.0 + p1.0) * 0.5, (p0.1 + p1.1) * 0.5));
                            self.touch_is_scroll = true;
                            self.in_pinch = true;
                            // Cancel any active 1-finger pointer drag cleanly so pinch never fights orbit/gizmos
                            if self.active_touch_id.take().is_some() {
                                self.pending_events.push(PlatformEvent::MouseButton {
                                    button: winit::event::MouseButton::Left,
                                    state: winit::event::ElementState::Released,
                                });
                            }
                        }
                    }
                    winit::event::TouchPhase::Moved => {
                        self.touch_points
                            .insert(touch.id, (touch.location.x, touch.location.y));
                        if self.touch_points.len() >= 2 {
                            self.touch_is_scroll = true;
                            self.in_pinch = true;
                            let mut pts: Vec<(u64, (f64, f64))> = self
                                .touch_points
                                .iter()
                                .map(|(&id, &p)| (id, p))
                                .collect();
                            pts.sort_by_key(|&(id, _)| id);
                            let pts = [pts[0].1, pts[1].1];
                            let sf = self
                                .window
                                .as_ref()
                                .map(|w| w.winit_window.scale_factor() as f32)
                                .unwrap_or(1.0);
                            let mid_x = (pts[0].0 + pts[1].0) * 0.5;
                            let mid_y = (pts[0].1 + pts[1].1) * 0.5;
                            let cx = (mid_x as f32) / sf;
                            let cy = (mid_y as f32) / sf;

                            if let Some((prev_mx, prev_my)) = self.pinch_last_center {
                                let pdx = (mid_x - prev_mx) as f32 / sf;
                                let pdy = (mid_y - prev_my) as f32 / sf;
                                if pdx.abs() > 0.05 || pdy.abs() > 0.05 {
                                    if let Some(prev) =
                                        self.pending_events.iter_mut().rev().find_map(|e| match e {
                                            PlatformEvent::PinchPan {
                                                delta_x,
                                                delta_y,
                                                center_x,
                                                center_y,
                                            } => Some((delta_x, delta_y, center_x, center_y)),
                                            _ => None,
                                        })
                                    {
                                        *prev.0 += pdx;
                                        *prev.1 += pdy;
                                        *prev.2 = cx;
                                        *prev.3 = cy;
                                    } else {
                                        self.pending_events.push(PlatformEvent::PinchPan {
                                            delta_x: pdx,
                                            delta_y: pdy,
                                            center_x: cx,
                                            center_y: cy,
                                        });
                                    }
                                    self.pinch_last_center = Some((mid_x, mid_y));
                                }
                            } else {
                                self.pinch_last_center = Some((mid_x, mid_y));
                            }

                            let current_dist = (pts[0].0 - pts[1].0).hypot(pts[0].1 - pts[1].1);
                            if let Some(prev_dist) = self.pinch_dist {
                                if prev_dist > 14.0 && current_dist > 14.0 {
                                    let scale = (current_dist / prev_dist) as f32;
                                    if (scale - 1.0).abs() > 0.002 {
                                        self.pending_events.push(PlatformEvent::PinchZoom {
                                            scale: scale.clamp(0.72, 1.38),
                                            center_x: cx,
                                            center_y: cy,
                                        });
                                        self.pinch_dist = Some(current_dist);
                                    }
                                }
                            } else {
                                self.pinch_dist = Some(current_dist);
                            }

                            let cur_ang = (pts[1].1 - pts[0].1).atan2(pts[1].0 - pts[0].0);
                            if let Some(prev_ang) = self.pinch_angle {
                                if current_dist > 20.0 {
                                    let mut delta = cur_ang - prev_ang;
                                    while delta > std::f64::consts::PI {
                                        delta -= std::f64::consts::TAU;
                                    }
                                    while delta < -std::f64::consts::PI {
                                        delta += std::f64::consts::TAU;
                                    }
                                    if delta.abs() > 0.002 {
                                        self.pending_events.push(PlatformEvent::PinchRotate {
                                            delta_rad: delta as f32,
                                            center_x: cx,
                                            center_y: cy,
                                        });
                                        self.pinch_angle = Some(cur_ang);
                                    }
                                }
                            } else {
                                self.pinch_angle = Some(cur_ang);
                            }
                        }
                    }
                    winit::event::TouchPhase::Ended | winit::event::TouchPhase::Cancelled => {
                        self.touch_points.remove(&touch.id);
                        if self.touch_points.len() < 2 {
                            self.pinch_dist = None;
                            self.pinch_angle = None;
                            self.pinch_last_center = None;
                        }
                        if self.touch_points.is_empty() {
                            self.in_pinch = false;
                        }
                    }
                }

                let mut should_request_redraw = true;
                if !self.in_pinch
                    && touch.phase == winit::event::TouchPhase::Started
                    && self.active_touch_id.is_none()
                {
                    self.active_touch_id = Some(touch.id);
                    self.touch_start_pos = Some((touch.location.x, touch.location.y));
                    self.touch_last_pos = Some((touch.location.x, touch.location.y));
                    self.touch_is_scroll = false;
                    self.last_touch_move_time = Some(std::time::Instant::now());
                    self.touch_velocity = (0.0, 0.0);
                    self.fling_velocity = None;
                    self.fling_last_time = None;
                }

                if !self.in_pinch && self.active_touch_id == Some(touch.id) {
                    match touch.phase {
                        winit::event::TouchPhase::Started => {
                            self.pending_events.push(PlatformEvent::Touch {
                                id: touch.id,
                                phase: touch.phase,
                                x: touch.location.x,
                                y: touch.location.y,
                            });
                            self.pending_events.push(PlatformEvent::MouseMoved {
                                x: touch.location.x,
                                y: touch.location.y,
                            });
                            self.pending_events.push(PlatformEvent::MouseButton {
                                button: winit::event::MouseButton::Left,
                                state: winit::event::ElementState::Pressed,
                            });
                        }
                        winit::event::TouchPhase::Moved => {
                            let now = std::time::Instant::now();
                            let (lx, ly) = self
                                .touch_last_pos
                                .unwrap_or((touch.location.x, touch.location.y));
                            let (sx, sy) = self
                                .touch_start_pos
                                .unwrap_or((touch.location.x, touch.location.y));
                            let sf = self
                                .window
                                .as_ref()
                                .map(|w| w.winit_window.scale_factor() as f32)
                                .unwrap_or(1.0);
                            let dx = (touch.location.x - lx) as f32 / sf;
                            let dy = (touch.location.y - ly) as f32 / sf;
                            let total_dist =
                                (touch.location.x - sx).hypot(touch.location.y - sy) / sf as f64;
                            if dx.abs() < 0.35 && dy.abs() < 0.35 && !self.touch_is_scroll {
                                should_request_redraw = false;
                            }
                            self.touch_last_pos = Some((touch.location.x, touch.location.y));
                            if let Some(prev_t) = self.last_touch_move_time {
                                let dt = (now - prev_t).as_secs_f32();
                                if dt > 0.001 && dt < 0.15 {
                                    let inst_vx = dx / dt;
                                    let inst_vy = dy / dt;
                                    self.touch_velocity = (
                                        self.touch_velocity.0 * 0.45 + inst_vx * 0.55,
                                        self.touch_velocity.1 * 0.45 + inst_vy * 0.55,
                                    );
                                }
                            }
                            self.last_touch_move_time = Some(now);

                            // Touch Slop: once finger moves > 8.0 dp, gesture is classified as a drag/scroll
                            if !self.touch_is_scroll && total_dist > 8.0 {
                                self.touch_is_scroll = true;
                            }

                            if let Some(PlatformEvent::Touch {
                                phase: winit::event::TouchPhase::Moved,
                                x,
                                y,
                                ..
                            }) = self.pending_events.last_mut()
                            {
                                *x = touch.location.x;
                                *y = touch.location.y;
                            } else {
                                self.pending_events.push(PlatformEvent::Touch {
                                    id: touch.id,
                                    phase: touch.phase,
                                    x: touch.location.x,
                                    y: touch.location.y,
                                });
                            }

                            // Coalesce MouseMoved: update existing MouseMoved in queue
                            if let Some(pos) =
                                self.pending_events.iter_mut().rev().find_map(|e| match e {
                                    PlatformEvent::MouseMoved { x, y } => Some((x, y)),
                                    _ => None,
                                })
                            {
                                *pos.0 = touch.location.x;
                                *pos.1 = touch.location.y;
                            } else {
                                self.pending_events.push(PlatformEvent::MouseMoved {
                                    x: touch.location.x,
                                    y: touch.location.y,
                                });
                            }

                            // Emit TouchScroll (NOT MouseWheel) for UI scroll containers so 1-finger drag never zooms 3D/node canvases
                            if self.touch_is_scroll
                                && self.touch_points.len() < 2
                                && (dx.abs() > 0.01 || dy.abs() > 0.01)
                            {
                                should_request_redraw = true;
                                if let Some(delta) =
                                    self.pending_events.iter_mut().rev().find_map(|e| match e {
                                        PlatformEvent::TouchScroll { delta_x, delta_y } => {
                                            Some((delta_x, delta_y))
                                        }
                                        _ => None,
                                    })
                                {
                                    *delta.0 += dx;
                                    *delta.1 += dy;
                                } else {
                                    self.pending_events.push(PlatformEvent::TouchScroll {
                                        delta_x: dx,
                                        delta_y: dy,
                                    });
                                }
                            }
                        }
                        winit::event::TouchPhase::Ended => {
                            self.pending_events.push(PlatformEvent::Touch {
                                id: touch.id,
                                phase: touch.phase,
                                x: touch.location.x,
                                y: touch.location.y,
                            });
                            self.pending_events.push(PlatformEvent::MouseMoved {
                                x: touch.location.x,
                                y: touch.location.y,
                            });
                            self.pending_events.push(PlatformEvent::MouseButton {
                                button: winit::event::MouseButton::Left,
                                state: winit::event::ElementState::Released,
                            });
                            // If finger did not drag/scroll beyond slop, this is a tap!
                            if !self.touch_is_scroll {
                                self.pending_events.push(PlatformEvent::Tap {
                                    x: touch.location.x,
                                    y: touch.location.y,
                                });
                            } else if self
                                .last_touch_move_time
                                .is_some_and(|t| t.elapsed().as_millis() < 100)
                            {
                                let (vx, vy) = self.touch_velocity;
                                if (vx * vx + vy * vy).sqrt() > 140.0 {
                                    self.fling_velocity = Some((
                                        vx.clamp(-3200.0, 3200.0),
                                        vy.clamp(-3200.0, 3200.0),
                                    ));
                                    self.fling_last_time = Some(std::time::Instant::now());
                                }
                            }
                            self.active_touch_id = None;
                            self.touch_start_pos = None;
                            self.touch_last_pos = None;
                            self.touch_is_scroll = false;
                            self.last_touch_move_time = None;
                            self.touch_velocity = (0.0, 0.0);
                        }
                        winit::event::TouchPhase::Cancelled => {
                            self.pending_events.push(PlatformEvent::Touch {
                                id: touch.id,
                                phase: touch.phase,
                                x: touch.location.x,
                                y: touch.location.y,
                            });
                            self.pending_events.push(PlatformEvent::MouseButton {
                                button: winit::event::MouseButton::Left,
                                state: winit::event::ElementState::Released,
                            });
                            self.active_touch_id = None;
                            self.touch_start_pos = None;
                            self.touch_last_pos = None;
                            self.touch_is_scroll = false;
                            self.last_touch_move_time = None;
                            self.touch_velocity = (0.0, 0.0);
                            self.fling_velocity = None;
                        }
                    }
                }
                if should_request_redraw {
                    if let Some(w) = &mut self.window {
                        w.request_redraw();
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let winit::keyboard::PhysicalKey::Code(key) = event.physical_key {
                    if event.state == winit::event::ElementState::Pressed {
                        self.pending_events.push(PlatformEvent::KeyDown { key });
                    } else {
                        self.pending_events.push(PlatformEvent::KeyUp { key });
                    }
                }

                if event.state == winit::event::ElementState::Pressed {
                    if let Some(text) = event.text {
                        for c in text.chars() {
                            if !c.is_control() {
                                self.pending_events.push(PlatformEvent::CharTyped(c));
                            }
                        }
                    }
                }
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Ime(winit::event::Ime::Preedit(text, _)) => {
                self.pending_events.push(PlatformEvent::ImePreedit(text));
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Ime(winit::event::Ime::Commit(text)) => {
                self.pending_events
                    .push(PlatformEvent::ImePreedit(String::new()));
                for c in text.chars() {
                    if c == '\n' {
                        self.pending_events.push(PlatformEvent::KeyDown {
                            key: winit::keyboard::KeyCode::Enter,
                        });
                    } else if !c.is_control() {
                        self.pending_events.push(PlatformEvent::CharTyped(c));
                    }
                }
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                self.pending_events.push(PlatformEvent::Focused(focused));
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.pending_events.push(PlatformEvent::Occluded(occluded));
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.render(event_loop);
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _event: ()) {
        if let Some(w) = &mut self.window {
            w.request_redraw();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(wakeup) = self.next_wakeup {
            if std::time::Instant::now() >= wakeup {
                self.next_wakeup = None;
                if let Some(w) = &mut self.window {
                    w.request_redraw();
                }
            } else {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(wakeup));
            }
        } else {
            event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.window = None;
    }
}
