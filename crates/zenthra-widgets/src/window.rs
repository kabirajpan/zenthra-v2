// crates/zenthra-widgets/src/window.rs

use crate::macros::Style;
use crate::ui::{DrawCommand, Ui};
use zenthra_core::{Align, Color, Id, Response};

pub struct FloatingWindowBuilder<'u, 'a, 'b> {
    ui: &'u mut Ui<'a>,
    id: Id,
    title: String,
    is_open: &'b mut bool,
    pos: &'b mut [f32; 2],

    // Styling
    width: f32,
    height: f32,
    bg: zenthra_core::Background,
    border_color: Color,
    border_width: f32,
    radius: f32,
    shadow_color: Color,
    shadow_blur: f32,
    shadow_offset: [f32; 2],

    // Header Styling
    header_bg: zenthra_core::Background,
    header_text_color: Color,
    header_height: f32,

    closable: bool,
    modal: bool,
    light_dismiss: bool,
    backdrop_filter: Option<zenthra_core::BackdropFilter>,
    custom_z_index: Option<f32>,
}

impl<'u, 'a, 'b> FloatingWindowBuilder<'u, 'a, 'b> {
    pub fn new(
        ui: &'u mut Ui<'a>,
        title: &str,
        is_open: &'b mut bool,
        pos: &'b mut [f32; 2],
    ) -> Self {
        let id = ui.id();
        Self {
            ui,
            id,
            title: title.to_string(),
            is_open,
            pos,

            width: 320.0,
            height: 400.0,
            bg: Color::rgb(0.1, 0.1, 0.12).into(),
            border_color: Color::rgb(0.3, 0.3, 0.35),
            border_width: 1.0,
            radius: 8.0,
            shadow_color: Color::rgba(0.0, 0.0, 0.0, 0.5),
            shadow_blur: 20.0,
            shadow_offset: [0.0, 10.0],

            header_bg: Color::rgb(0.15, 0.15, 0.18).into(),
            header_text_color: Color::WHITE,
            header_height: 40.0,

            closable: true,
            modal: false,
            light_dismiss: false,
            backdrop_filter: None,
            custom_z_index: None,
        }
    }

    pub fn modal(mut self, modal: bool) -> Self {
        self.modal = modal;
        self
    }

    pub fn z_index(mut self, z: f32) -> Self {
        self.custom_z_index = Some(z);
        self
    }

    pub fn light_dismiss(mut self, dismiss: bool) -> Self {
        self.light_dismiss = dismiss;
        self
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }

    pub fn height(mut self, h: f32) -> Self {
        self.height = h;
        self
    }

    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    pub fn bg(mut self, bg: impl Into<zenthra_core::Background>) -> Self {
        self.bg = bg.into();
        self
    }

    pub fn backdrop_filter(mut self, filter: zenthra_core::BackdropFilter) -> Self {
        self.backdrop_filter = Some(filter);
        self
    }

    pub fn border(mut self, border: impl Into<zenthra_core::Border>) -> Self {
        match border.into() {
            zenthra_core::Border::None => {
                self.border_color = Color::TRANSPARENT;
                self.border_width = 0.0;
            }
            zenthra_core::Border::Solid(c, w) => {
                self.border_color = c;
                self.border_width = w;
            }
        }
        self
    }

    pub fn radius_all(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub fn shadow(mut self, color: Color, x: f32, y: f32, blur: f32) -> Self {
        self.shadow_color = color;
        self.shadow_offset = [x, y];
        self.shadow_blur = blur;
        self
    }

    pub fn header_bg(mut self, bg: impl Into<zenthra_core::Background>) -> Self {
        self.header_bg = bg.into();
        self
    }

    pub fn header_text_color(mut self, color: Color) -> Self {
        self.header_text_color = color;
        self
    }

    pub fn header_height(mut self, height: f32) -> Self {
        self.header_height = height;
        self
    }

    #[inline(always)]
    pub fn show<F>(self, content: F) -> Response
    where
        F: FnOnce(&mut Ui),
    {
        let mut content = Some(content);
        self.show_dyn(&mut content)
    }

    fn show_dyn(self, content: &mut dyn crate::ui::UiOnceContent) -> Response {
        let id = self.id;
        let z_key = crate::ui::z_key(id);
        let modal_key = crate::ui::modal_key(id);
        let overlay_key = crate::ui::overlay_key(id);
        let opened_key = crate::ui::opened_key(id);

        if !*self.is_open {
            self.ui.interaction_state.remove(&z_key);
            self.ui.interaction_state.remove(&modal_key);
            self.ui.interaction_state.remove(&overlay_key);
            self.ui.interaction_state.remove(&opened_key);
            if self.ui.modal_window_id == Some(id) {
                self.ui.modal_active = false;
                self.ui.modal_window_id = None;
            }
            return Response {
                clicked: false,
                hovered: false,
                pressed: false,
                submitted: false,
                changed: false,
            };
        }

        let drag_id = Id::from_u64((id.raw() << 8) | 1);

        // If custom z-index was provided, assign it; otherwise promote newly opened window to top z (default range: 20..39)
        if let Some(custom_z) = self.custom_z_index {
            self.ui.interaction_state.insert(z_key, custom_z);
        } else if !self.ui.interaction_state.contains_key(&z_key) {
            let max_z_key = Id::from_u64(999999999);
            let max_z = self
                .ui
                .interaction_state
                .get(&max_z_key)
                .copied()
                .unwrap_or(20.0)
                .max(20.0);
            let new_z = (max_z + 1.0).min(39.0);
            self.ui.interaction_state.insert(max_z_key, new_z);
            self.ui.interaction_state.insert(z_key, new_z);
            self.ui.needs_redraw = true;
        }

        // Store modal & overlay state
        self.ui
            .interaction_state
            .insert(modal_key, if self.modal { 1.0 } else { 0.0 });
        self.ui.interaction_state.insert(overlay_key, 1.0);
        self.ui.active_overlays.push(id);
        if self.modal {
            self.ui.modal_active = true;
            self.ui.modal_window_id = Some(id);
        }

        let mut is_dragging = self
            .ui
            .interaction_state
            .get(&drag_id)
            .map(|&v| v > 0.5)
            .unwrap_or(false);

        // Window position
        let win_x = self.pos[0];
        let win_y = self.pos[1];

        // Register window bounding box so occlusion detection knows its bounds immediately
        self.ui.record_layout(
            id,
            zenthra_core::Rect::new(win_x, win_y, self.width, self.height),
        );

        // Is hovered check (uses occlusion detection internally)
        let is_hovered = self
            .ui
            .is_hovered(id, win_x, win_y, self.width, self.height);

        // Check if the window was already open in the previous frame
        let was_already_open = self.ui.interaction_state.insert(opened_key, 1.0).is_some();

        // Light dismiss logic
        if self.light_dismiss && self.ui.clicked && !is_hovered && was_already_open {
            *self.is_open = false;
            self.ui.consume_click();
            self.ui.interaction_state.remove(&z_key);
            self.ui.interaction_state.remove(&modal_key);
            self.ui.interaction_state.remove(&overlay_key);
            self.ui.interaction_state.remove(&opened_key);
            if self.ui.modal_window_id == Some(id) {
                self.ui.modal_active = false;
                self.ui.modal_window_id = None;
            }
            self.ui.needs_redraw = true;
            return Response {
                clicked: true,
                hovered: false,
                pressed: false,
                submitted: false,
                changed: false,
            };
        }

        // Active focus z-order promotion logic
        if self.ui.clicked && is_hovered {
            let max_z_key = Id::from_u64(999999999);
            let max_z = self
                .ui
                .interaction_state
                .get(&max_z_key)
                .copied()
                .unwrap_or(20.0)
                .max(20.0);
            let new_z = (max_z + 1.0).min(39.0);
            self.ui.interaction_state.insert(max_z_key, new_z);
            self.ui.interaction_state.insert(z_key, new_z);
            self.ui.needs_redraw = true;
        }

        // Capture start length of overlays
        let start_len = self.ui.overlays.len();
        let hit_start_len = self.ui.overlay_hit_surfaces.len();

        let is_open = self.is_open;
        let pos = self.pos;
        let ui = self.ui;

        let title = self.title;
        let modal = self.modal;
        let closable = self.closable;
        let width = self.width;
        let height = self.height;
        let bg = self.bg;
        let border_color = self.border_color;
        let border_width = self.border_width;
        let radius = self.radius;
        let shadow_color = self.shadow_color;
        let shadow_offset = self.shadow_offset;
        let shadow_blur = self.shadow_blur;
        let header_height = self.header_height;
        let header_bg = self.header_bg;
        let header_text_color = self.header_text_color;

        // Set current window ID context
        let prev_win_id = ui.current_window_id;
        ui.current_window_id = Some(id);
        ui.active_overlay_stack.push(id);

        ui.overlay(|ui| {
            // Draw modal backdrop if modal
            if modal {
                ui.record_hit_surface(crate::ui::HitSurface {
                    id,
                    z_index: ui.interaction_state.get(&z_key).copied().unwrap_or(20.0) - 0.1,
                    layer: 2,
                    rect: zenthra_core::Rect::new(0.0, 0.0, ui.width, ui.height),
                    clip_rect: zenthra_core::Rect::new(-100000.0, -100000.0, 2000000.0, 2000000.0),
                    subtree_count: 1,
                    blocks_pointer: true,
                });
                ui.draws
                    .push(crate::ui::DrawCommand::Rect(crate::ui::RectDraw {
                        instance: zenthra_render::RectInstance {
                            pos: [0.0, 0.0],
                            size: [ui.width, ui.height],
                            color: Color::rgba(0.0, 0.0, 0.0, 0.4).to_array(),
                            radius: [0.0; 4],
                            border_width: 0.0,
                            border_color: Color::TRANSPARENT.to_array(),
                            shadow_color: Color::TRANSPARENT.to_array(),
                            shadow_offset: [0.0, 0.0],
                            shadow_blur: 0.0,
                            clip_rect: [0.0, 0.0, 9999.0, 9999.0],
                            ..Default::default()
                        },
                    }));
            }

            let win_z = ui.interaction_state.get(&z_key).copied().unwrap_or(20.0);
            let mut container = ui
                .container()
                .raw_id(id)
                .overlay()
                .z_index(win_z)
                .pos(win_x, win_y)
                .width(width)
                .height(height)
                .bg(bg)
                .border((border_color, border_width))
                .radius_all(radius)
                .shadow(
                    shadow_color,
                    shadow_offset[0],
                    shadow_offset[1],
                    shadow_blur,
                )
                .clip(true);
            if let Some(ref filter) = self.backdrop_filter {
                container = container.backdrop_filter(filter.clone());
            }
            container.show(|ui| {
                let mut close_clicked = false;
                let header_c = ui
                    .container()
                    .fill_x()
                    .height(header_height)
                    .bg(header_bg)
                    .padding_x(15.0)
                    .row()
                    .halign(Align::SpaceBetween)
                    .valign(Align::Center);
                let header_res = header_c.show(|ui| {
                    // Left spacer to balance close button width for centering
                    ui.spacing(20.0);

                    ui.text(&title)
                        .color(header_text_color)
                        .font_weight(zenthra_text::prelude::FontWeight::Bold)
                        .show();

                    if closable {
                        if ui
                            .button("×")
                            .bg(Color::TRANSPARENT)
                            .hover(Style::bg(Color::rgba(1.0, 1.0, 1.0, 0.1)))
                            .color(header_text_color)
                            .padding(4.0, 8.0, 4.0, 8.0)
                            .radius_all(4.0)
                            .size(16.0)
                            .show()
                            .clicked
                        {
                            close_clicked = true;
                        }
                    } else {
                        ui.spacing(20.0);
                    }
                });

                if close_clicked {
                    *is_open = false;
                    ui.request_redraw();
                }

                // --- Dragging Logic ---
                if header_res.pressed && ui.clicked && !close_clicked {
                    if !is_dragging {
                        is_dragging = true;
                        ui.interaction_state.insert(drag_id, 1.0);
                        // Store drag offset in interaction state
                        let ox_id = Id::from_u64((id.raw() << 8) | 2);
                        let oy_id = Id::from_u64((id.raw() << 8) | 3);
                        ui.interaction_state.insert(ox_id, ui.mouse_x - win_x);
                        ui.interaction_state.insert(oy_id, ui.mouse_y - win_y);
                    }
                }

                if is_dragging {
                    if ui.mouse_down {
                        let ox_id = Id::from_u64((id.raw() << 8) | 2);
                        let oy_id = Id::from_u64((id.raw() << 8) | 3);
                        let ox = ui.interaction_state.get(&ox_id).cloned().unwrap_or(0.0);
                        let oy = ui.interaction_state.get(&oy_id).cloned().unwrap_or(0.0);

                        pos[0] = ui.mouse_x - ox;
                        pos[1] = ui.mouse_y - oy;
                        ui.request_redraw();
                    } else {
                        is_dragging = false;
                        ui.interaction_state.insert(drag_id, 0.0);
                    }
                }

                // --- Content ---
                ui.container()
                    .fill_x()
                    .fill_y()
                    .padding_all(15.0)
                    .show_dyn(content);
            });
        });

        // Restore window context
        ui.active_overlay_stack.pop();
        ui.current_window_id = prev_win_id;

        // Drain window's draw commands from ui.overlays and save in window_overlays
        let window_cmds = ui.overlays.drain(start_len..).collect::<Vec<_>>();
        {
            use std::fs::OpenOptions;
            use std::io::Write;
            if let Ok(mut file) = OpenOptions::new()
                .create(true)
                .append(true)
                .open("window_debug.log")
            {
                let _ = writeln!(file, "WINDOW {} DRAWS: count={}", title, window_cmds.len());
                for (i, cmd) in window_cmds.iter().enumerate() {
                    match cmd {
                        DrawCommand::Rect(r) => {
                            let _ = writeln!(
                                file,
                                "  [{}] Rect: pos={:?}, size={:?}, color={:?}, clip_rect={:?}",
                                i,
                                r.instance.pos,
                                r.instance.size,
                                r.instance.color,
                                r.instance.clip_rect
                            );
                        }
                        DrawCommand::Text(t) => {
                            let _ = writeln!(
                                file,
                                "  [{}] Text: text='{}', pos={:?}, clip={:?}",
                                i, t.text, t.pos, t.clip
                            );
                        }
                        DrawCommand::OverlayRect(o) => {
                            let _ = writeln!(
                                file,
                                "  [{}] OverlayRect: pos={:?}, size={:?}, clip={:?}",
                                i,
                                [o.x, o.y],
                                [o.width, o.height],
                                o.clip
                            );
                        }
                        DrawCommand::Image(img) => {
                            let _ = writeln!(
                                file,
                                "  [{}] Image: pos={:?}, size={:?}, clip_rect={:?}",
                                i, img.instance.pos, img.instance.size, img.instance.clip_rect
                            );
                        }
                        DrawCommand::BackdropBlur(b) => {
                            let _ = writeln!(
                                file,
                                "  [{}] BackdropBlur: pos=[{},{}], size=[{},{}], blur_radius={}",
                                i, b.x, b.y, b.width, b.height, b.blur_radius
                            );
                        }
                        DrawCommand::CustomPostProcess(cp) => {
                            let _ = writeln!(file, "  [{}] CustomPostProcess: pos=[{},{}], size=[{},{}], shader_id={}, blur_radius={}", i, cp.x, cp.y, cp.width, cp.height, cp.shader_id, cp.blur_radius);
                        }
                        DrawCommand::CustomRender(cr) => {
                            let _ = writeln!(
                                file,
                                "  [{}] CustomRender: id={}, rect={:?}, clip={:?}",
                                i, cr.renderer_id, cr.rect, cr.clip_rect
                            );
                        }
                    }
                }
            }
        }
        ui.window_overlays.push((id, window_cmds));
        let mut win_hits = ui.overlay_hit_surfaces.drain(hit_start_len..).collect::<Vec<_>>();
        for h in &mut win_hits {
            h.layer = 2;
        }
        ui.window_overlay_hit_surfaces.push((id, win_hits));
        ui.current_window_id = prev_win_id;
        ui.active_overlay_stack.pop();

        Response {
            clicked: false,
            hovered: is_hovered,
            pressed: is_dragging,
            submitted: false,
            changed: false,
        }
    }
}
