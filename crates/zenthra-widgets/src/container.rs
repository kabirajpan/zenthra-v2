pub use crate::style_ext::resolve_background;
use crate::style_ext::BoxStyleExt;
use crate::ui::{DrawCommand, RectDraw, Ui};
pub use zenthra_core::BorderAlignment;
use zenthra_core::{Align, BoxStyle, Color, Styleable};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    Row,
    Column,
    Stack,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Wrap {
    #[default]
    NoWrap,
    Auto,
    Wrap,
    WrapReverse,
    RightToLeft,
    RightToLeftReverse,
}

pub struct ContainerBuilder<'u, 'a> {
    ui: &'u mut Ui<'a>,
    direction: Direction,
    halign: Align,
    valign: Align,
    wrap: Wrap,
    children_draws: Vec<DrawCommand>,
    child_sizes: Vec<(f32, f32)>,
    child_ranges: Vec<(usize, usize)>,
    child_origins: Vec<(f32, f32)>,
    start_x: f32,
    start_y: f32,
    pos_x: Option<f32>,
    pos_y: Option<f32>,
    pub style: BoxStyle,
    gap: f32,
    render_mode: Option<zenthra_core::RenderMode>,
    scroll_x: bool,
    scroll_y: bool,
    show_scrollbars: bool,
    clip: Option<bool>,
    pub id: zenthra_core::Id,
    is_absolute: bool,
    is_overlay: bool,
    backdrop_blur: Option<f32>,
    post_process_shader: Option<&'static str>,
    post_process_params: [f32; 8],
    backdrop_filter: Option<zenthra_core::BackdropFilter>,
    draggable_window: bool,
    pub role: Option<zenthra_core::Role>,
    pub custom_id: bool,
    pub interactive: bool,
    pub cursor: Option<crate::text::CursorIcon>,
    pub hover_state: Option<crate::macros::WidgetStateOverrides>,
    pub active_state: Option<crate::macros::WidgetStateOverrides>,
    pub z_index: Option<f32>,
}

impl<'u, 'a> Styleable for ContainerBuilder<'u, 'a> {
    #[inline]
    fn box_style_mut(&mut self) -> &mut BoxStyle {
        &mut self.style
    }

    #[inline]
    fn box_style(&self) -> &BoxStyle {
        &self.style
    }
}

// Single-source macro generates all BoxStyle builder methods (.width, .height, .padding, .radius, .bg, .border, .shadow, etc.)
impl_box_style_methods!(ContainerBuilder);
impl_interaction_state_methods!(ContainerBuilder);

impl<'u, 'a> ContainerBuilder<'u, 'a> {
    pub fn new(ui: &'u mut Ui<'a>) -> Self {
        let id = ui.id();
        Self {
            ui,
            direction: Direction::Column,
            halign: Align::Left,
            valign: Align::Top,
            wrap: Wrap::NoWrap,
            children_draws: Vec::new(),
            child_sizes: Vec::new(),
            child_ranges: Vec::new(),
            child_origins: Vec::new(),
            custom_id: false,
            interactive: false,
            cursor: None,
            start_x: 0.0,
            start_y: 0.0,
            pos_x: None,
            pos_y: None,
            style: BoxStyle::new(),
            gap: 0.0,
            render_mode: None,
            scroll_x: false,
            scroll_y: false,
            show_scrollbars: true,
            clip: None,
            id,
            is_absolute: false,
            is_overlay: false,
            backdrop_blur: None,
            post_process_shader: None,
            post_process_params: [0.0, 1.0, 1.0, 1.0, 0.0, 1.0, 0.0, 0.0],
            backdrop_filter: None,
            draggable_window: false,
            role: None,
            hover_state: None,
            active_state: None,
            z_index: None,
        }
    }

    /// Sets explicit position for the container, taking it out of parent layout flow.
    pub fn pos(mut self, x: f32, y: f32) -> Self {
        self.pos_x = Some(x);
        self.pos_y = Some(y);
        self.is_absolute = true;
        self
    }

    pub fn scroll(mut self, enabled: bool) -> Self {
        self.scroll_x = enabled;
        self.scroll_y = enabled;
        if enabled {
            self.clip = Some(true);
        }
        self
    }

    pub fn draggable_window(mut self, drag: bool) -> Self {
        self.draggable_window = drag;
        self
    }

    /// Automatically applies mobile safe-area insets (status bar, camera notch, navigation pill)
    /// to this container's padding.
    pub fn safe_area_padding(mut self) -> Self {
        let (top, right, bottom, left) = self.ui.safe_area_insets();
        self.style.padding.top += top;
        self.style.padding.right += right;
        self.style.padding.bottom += bottom;
        self.style.padding.left += left;
        self
    }

    pub fn scroll_x(mut self, enabled: bool) -> Self {
        self.scroll_x = enabled;
        if enabled {
            self.clip = Some(true);
        }
        self
    }

    pub fn scroll_y(mut self, enabled: bool) -> Self {
        self.scroll_y = enabled;
        if enabled {
            self.clip = Some(true);
        }
        self
    }

    /// Controls whether scrollbar thumbs are visually rendered (default: true).
    pub fn scrollbars(mut self, show: bool) -> Self {
        self.show_scrollbars = show;
        self
    }

    /// Force clip the overflowing content bounds of this container.
    pub fn clip(mut self, enabled: bool) -> Self {
        self.clip = Some(enabled);
        self
    }

    pub fn row(mut self) -> Self {
        self.direction = Direction::Row;
        self
    }

    pub fn column(mut self) -> Self {
        self.direction = Direction::Column;
        self
    }

    pub fn stack(mut self) -> Self {
        self.direction = Direction::Stack;
        self
    }

    pub fn wrap(mut self, strategy: Wrap) -> Self {
        self.wrap = strategy;
        self
    }

    pub fn align(mut self, align: Align) -> Self {
        self.halign = align;
        self.valign = align;
        self
    }

    pub fn halign(mut self, align: Align) -> Self {
        self.halign = align;
        self
    }

    pub fn valign(mut self, align: Align) -> Self {
        self.valign = align;
        self
    }

    pub fn gap(mut self, g: f32) -> Self {
        self.gap = g;
        self
    }

    pub fn id(mut self, id: impl std::hash::Hash) -> Self {
        self.id = self.ui.id_from(id);
        self.custom_id = true;
        self
    }

    pub fn raw_id(mut self, id: zenthra_core::Id) -> Self {
        self.id = id;
        self.custom_id = true;
        self
    }

    pub fn interactive(mut self, interactive: bool) -> Self {
        self.interactive = interactive;
        self
    }

    pub fn cursor(mut self, icon: crate::text::CursorIcon) -> Self {
        self.cursor = Some(icon);
        self
    }

    /// Enable glassmorphism: blurs the scene content behind this container.
    /// `radius` is in logical pixels — higher values produce a softer, deeper blur.
    /// Typically 10.0–40.0. Combine with a semi-transparent `.bg()` for the frosted glass look.
    pub fn backdrop_blur(mut self, radius: f32) -> Self {
        self.backdrop_blur = Some(radius);
        self
    }

    pub fn shader(mut self, shader_id: &'static str) -> Self {
        self.post_process_shader = Some(shader_id);
        self
    }

    pub fn backdrop_filter(mut self, filter: zenthra_core::BackdropFilter) -> Self {
        self.backdrop_filter = Some(filter);
        self
    }

    pub fn render_mode(mut self, mode: zenthra_core::RenderMode) -> Self {
        self.render_mode = Some(mode);
        self
    }

    pub fn overlay(mut self) -> Self {
        self.is_overlay = true;
        self
    }

    /// Sets explicit z-index for this container and all widgets nested within it.
    pub fn z_index(mut self, z: f32) -> Self {
        self.z_index = Some(z);
        self
    }

    pub fn role(mut self, role: zenthra_core::Role) -> Self {
        self.role = Some(role);
        self
    }

    #[inline(always)]
    pub fn show<F>(self, f: F) -> zenthra_core::Response
    where
        F: FnOnce(&mut Ui),
    {
        let mut f = Some(f);
        self.show_dyn(&mut f)
    }

    pub(crate) fn show_dyn(
        mut self,
        f: &mut dyn crate::ui::UiOnceContent,
    ) -> zenthra_core::Response {
        // 1. Capture style values and own ID
        let id = self.id;
        let width = self.style.width;
        let height = self.style.height;
        let padding_left = self.style.padding.left;
        let padding_right = self.style.padding.right;
        let padding_top = self.style.padding.top;
        let padding_bottom = self.style.padding.bottom;
        let margin_left = self.style.margin.left;
        let margin_right = self.style.margin.right;
        let margin_top = self.style.margin.top;
        let margin_bottom = self.style.margin.bottom;
        let border_width = self.style.border_width();
        let border_color = self.style.border_color();
        let fill_x = self.style.fill_x;
        let fill_y = self.style.fill_y;
        let min_width = self.style.min_width;
        let max_width = self.style.max_width;
        let min_height = self.style.min_height;
        let max_height = self.style.max_height;

        let actual_clip = self.clip.unwrap_or(self.scroll_x || self.scroll_y);

        self.start_x = self.ui.cursor_x;
        self.start_y = self.ui.cursor_y;
        let ox = self.pos_x.unwrap_or(self.start_x) + margin_left;
        let oy = self.pos_y.unwrap_or(self.start_y) + margin_top;

        // -- Save current Ui environment --
        let prev_dir = self.ui.direction;
        let prev_line_h = self.ui.line_height;
        let prev_base_x = self.ui.base_x;
        let prev_base_y = self.ui.base_y;
        let prev_offset_x = self.ui.offset_x;
        let prev_offset_y = self.ui.offset_y;
        let prev_viewport = self.ui.current_viewport;

        // Take and isolate state maps for children
        let prev_child_sizes = std::mem::take(&mut self.ui.child_sizes);
        let prev_child_ranges = std::mem::take(&mut self.ui.child_draw_ranges);
        let prev_child_origins = std::mem::take(&mut self.ui.child_origins);
        let prev_id_ranges = std::mem::take(&mut self.ui.id_ranges);
        let prev_id_log = std::mem::take(&mut self.ui.id_log);
        let prev_hit_ranges = std::mem::take(&mut self.ui.child_hit_ranges);

        let prev_max_x = self.ui.max_x;
        let prev_max_y = self.ui.max_y;

        let _id_log_start_idx = self.ui.id_log.len();

        // Set child environment
        if let Some(w) = width {
            self.ui.max_x = (ox + w - padding_right).min(prev_max_x);
        }
        if let Some(h) = height {
            self.ui.max_y = (oy + h - padding_bottom).min(prev_max_y);
        }

        self.ui.direction = self.direction;
        self.ui.line_height = 0.0;

        let mode = self.render_mode.unwrap_or(self.ui.current_render_mode());
        self.ui.render_mode_stack.push(mode);
        if mode == zenthra_core::RenderMode::Continuous {
            self.ui.needs_redraw = true;
        }

        let avail_w = if let Some(w) = width {
            w - padding_left - padding_right - 2.0 * border_width
        } else if self.scroll_x || prev_max_x >= 50_000.0 {
            100_000.0
        } else {
            (prev_max_x - ox - padding_left - padding_right - 2.0 * border_width - margin_right)
                .max(0.0)
        };
        let avail_h = if let Some(h) = height {
            h - padding_top - padding_bottom - 2.0 * border_width
        } else if self.scroll_y || prev_max_y >= 50_000.0 {
            100_000.0
        } else {
            (prev_max_y - oy - padding_top - padding_bottom - 2.0 * border_width - margin_bottom)
                .max(0.0)
        };

        // Important: If we are absolute, our internal boundary is NOT capped by prev_max_x.
        // This allows us to have a full width even at the edge of the screen.
        self.ui.max_x = if self.scroll_x || prev_max_x >= 50_000.0 {
            100_000.0
        } else {
            ox + padding_left + border_width + avail_w
        };
        self.ui.max_y = if self.scroll_y || prev_max_y >= 50_000.0 {
            100_000.0
        } else {
            oy + padding_top + border_width + avail_h
        };

        self.ui.semantic_stack.push(id);
        let role = self.role.unwrap_or(zenthra_core::Role::Container);
        self.ui.register_semantic(zenthra_core::SemanticNode::new(
            id,
            role,
            zenthra_core::Rect::new(ox, oy, 0.0, 0.0),
        ));

        let parent_draws = std::mem::take(&mut self.ui.draws);
        let parent_hit_surfaces = std::mem::take(&mut self.ui.draw_hit_surfaces);

        // Update global offsets for children (for visibility/culling logic)
        let prev_global_ox = self.ui.offset_x;
        let prev_global_oy = self.ui.offset_y;
        let prev_avail_w = self.ui.available_width;

        let (sx, sy) = if self.scroll_x || self.scroll_y {
            *self.ui.scroll_state.get(&id).unwrap_or(&(0.0, 0.0))
        } else {
            (0.0, 0.0)
        };

        self.ui.offset_x -= sx;
        self.ui.offset_y -= sy;
        self.ui.available_width = avail_w;

        self.ui.base_x = ox + padding_left + border_width;
        self.ui.base_y = oy + padding_top + border_width;
        self.ui.cursor_x = self.ui.base_x;
        self.ui.cursor_y = self.ui.base_y;

        // Update viewport for children if clipping is enabled
        if actual_clip {
            let cached_screen = self.ui.screen_layout_cache.get(&id).copied();
            let cached_recorded = self.ui.get_recorded_layout(id).map(|(r, _)| r);
            let (vx, vy) = if self.is_absolute || self.pos_x.is_some() || self.pos_y.is_some() {
                (ox + prev_global_ox, oy + prev_global_oy)
            } else if let Some(sr) = cached_screen {
                (sr.origin.x, sr.origin.y)
            } else if let Some(r) = cached_recorded {
                (r.origin.x + prev_global_ox, r.origin.y + prev_global_oy)
            } else {
                (ox + prev_global_ox, oy + prev_global_oy)
            };
            let vw = width
                .or_else(|| cached_screen.map(|r| r.size.width))
                .or_else(|| cached_recorded.map(|r| r.size.width))
                .unwrap_or((avail_w + padding_left + padding_right + 2.0 * border_width).max(0.0));
            let vh = height
                .or_else(|| cached_screen.map(|r| r.size.height))
                .or_else(|| cached_recorded.map(|r| r.size.height))
                .unwrap_or((avail_h + padding_top + padding_bottom + 2.0 * border_width).max(0.0));
            let my_screen_rect = [vx, vy, vw, vh];
            let parent_rect = [
                prev_viewport.origin.x,
                prev_viewport.origin.y,
                prev_viewport.size.width,
                prev_viewport.size.height,
            ];
            let intersected = if self.is_overlay {
                my_screen_rect
            } else {
                intersect_rects(my_screen_rect, parent_rect)
            };
            self.ui.current_viewport = zenthra_core::Rect::new(
                intersected[0],
                intersected[1],
                intersected[2],
                intersected[3],
            );
        }

        let prev_z = self.ui.current_z_index;
        if let Some(z) = self.z_index {
            self.ui.interaction_state.insert(crate::ui::z_key(id), z);
            self.ui.current_z_index = z;
        }

        // -- Run Children --
        if self.is_overlay {
            let key = crate::ui::overlay_key(id);
            self.ui.interaction_state.insert(key, 1.0);
            self.ui.active_overlays.push(id);
            self.ui.active_overlay_stack.push(id);
        }

        f.call_once(self.ui);

        if self.is_overlay {
            self.ui.active_overlay_stack.pop();
        }
        self.ui.current_z_index = prev_z;

        // Restore global offsets
        self.ui.offset_x = prev_global_ox;
        self.ui.offset_y = prev_global_oy;
        self.ui.available_width = prev_avail_w;

        // -- Restore Stacks and Environment --
        self.ui.render_mode_stack.pop();
        self.ui.semantic_stack.pop();
        self.ui.current_viewport = prev_viewport;

        // Capture everything the children created
        let child_ids_only = std::mem::replace(&mut self.ui.id_log, prev_id_log);
        let child_id_ranges = std::mem::replace(&mut self.ui.id_ranges, prev_id_ranges);
        self.children_draws = std::mem::replace(&mut self.ui.draws, parent_draws);
        let mut children_hits =
            std::mem::replace(&mut self.ui.draw_hit_surfaces, parent_hit_surfaces);
        let child_hit_ranges = std::mem::replace(&mut self.ui.child_hit_ranges, prev_hit_ranges);
        self.child_sizes = std::mem::replace(&mut self.ui.child_sizes, prev_child_sizes);
        self.child_ranges = std::mem::replace(&mut self.ui.child_draw_ranges, prev_child_ranges);
        self.child_origins = std::mem::replace(&mut self.ui.child_origins, prev_child_origins);

        let _id_log_end_idx = child_ids_only.len();

        // Restore cursor/base
        self.ui.direction = prev_dir;
        self.ui.line_height = prev_line_h;
        self.ui.base_x = prev_base_x;
        self.ui.base_y = prev_base_y;
        self.ui.offset_x = prev_offset_x;
        self.ui.offset_y = prev_offset_y;
        self.ui.cursor_x = self.start_x;
        self.ui.cursor_y = self.start_y;
        self.ui.max_x = prev_max_x;
        self.ui.max_y = prev_max_y;

        // -- Layout Engine --
        let n = self.child_sizes.len();
        let mut target_positions: Vec<(f32, f32)> = vec![(0.0, 0.0); n];
        let (content_w, content_h) = match self.wrap {
            Wrap::NoWrap => self.layout_no_wrap(ox, oy, avail_w, avail_h, &mut target_positions),
            Wrap::Auto => {
                // Auto wrapper: automatically wrap if direction is Row, not horizontally scrolling,
                // not single-row distributed (SpaceBetween/SpaceAround), not fixed-height, and children exceed available width.
                let should_wrap = self.direction == Direction::Row
                    && !self.scroll_x
                    && height.is_none()
                    && self.halign != Align::SpaceBetween
                    && self.halign != Align::SpaceAround
                    && (avail_w > 0.0)
                    && {
                        let total_w: f32 = self.child_sizes.iter().map(|(w, _)| *w).sum::<f32>()
                            + self.gap * (n.saturating_sub(1) as f32);
                        total_w > avail_w
                    };
                if should_wrap {
                    self.layout_wrap(ox, oy, avail_w, avail_h, &mut target_positions)
                } else {
                    self.layout_no_wrap(ox, oy, avail_w, avail_h, &mut target_positions)
                }
            }
            _ => self.layout_wrap(ox, oy, avail_w, avail_h, &mut target_positions),
        };

        let mut w = if fill_x {
            (self.ui.max_x - ox - margin_right).max(0.0) // use parent's right boundary, not global window width
        } else {
            width.unwrap_or(content_w + padding_left + padding_right + 2.0 * border_width)
        };

        if let Some(mw) = max_width {
            w = w.min(mw);
        }
        if let Some(mw) = min_width {
            w = w.max(mw);
        }

        let mut h = if fill_y {
            (self.ui.max_y - oy - margin_bottom).max(0.0) // use parent's bottom boundary, not global window height
        } else {
            height.unwrap_or(content_h + padding_top + padding_bottom + 2.0 * border_width)
        };

        if let Some(mh) = max_height {
            h = h.min(mh);
        }
        if let Some(mh) = min_height {
            h = h.max(mh);
        }

        let draw_start = self.ui.draws.len();
        let restore_z = self.ui.current_z_index;
        let my_effective_z = self.z_index.unwrap_or(restore_z);
        if let Some(z) = self.z_index {
            self.ui.current_z_index = z;
        }
        self.ui
            .record_layout(id, zenthra_core::Rect::new(ox, oy, w, h));
        if self.is_overlay || self.z_index.is_some_and(|z| z > 0.0) {
            self.ui.mark_occluder(id);
        }
        self.ui.current_z_index = restore_z;

        let max_sx = (content_w + padding_left + padding_right - w).max(0.0);
        let max_sy = (content_h + padding_top + padding_bottom - h).max(0.0);

        let (actual_ox, actual_oy, actual_w, actual_h) =
            if self.is_absolute || self.pos_x.is_some() || self.pos_y.is_some() {
                (ox + prev_global_ox, oy + prev_global_oy, w, h)
            } else if let Some(screen_rect) = self.ui.screen_layout_cache.get(&id) {
                (
                    screen_rect.origin.x,
                    screen_rect.origin.y,
                    screen_rect.size.width,
                    screen_rect.size.height,
                )
            } else if let Some((rect, _)) = self.ui.get_recorded_layout(id) {
                (
                    rect.origin.x + prev_global_ox,
                    rect.origin.y + prev_global_oy,
                    rect.size.width,
                    rect.size.height,
                )
            } else {
                (ox + prev_global_ox, oy + prev_global_oy, w, h)
            };

        let mouse_in_parent = if self.is_overlay {
            true
        } else {
            prev_viewport.contains(zenthra_core::Point::new(self.ui.mouse_x, self.ui.mouse_y))
        };

        let raw_in_rect = actual_w > 0.0
            && actual_h > 0.0
            && !self.ui.hover_suppressed()
            && mouse_in_parent
            && self
                .ui
                .mouse_in_rect(actual_ox, actual_oy, actual_w, actual_h);
        let raw_hover =
            raw_in_rect && !self.ui.is_occluded(id, self.ui.mouse_x, self.ui.mouse_y);
        let container_hover = raw_hover && self.ui.can_interact(id);

        if container_hover {
            let eff_cursor = self
                .hover_state
                .as_ref()
                .and_then(|h| h.cursor)
                .or(self.cursor);
            if let Some(cursor) = eff_cursor {
                self.ui.cursor_icon = cursor;
            }
            if let Some(ref tip) = self.hover_state.as_ref().and_then(|h| h.tooltip.as_ref()) {
                self.ui.draw_tooltip(tip);
            }
        }

        let has_hover_overrides = self
            .hover_state
            .as_ref()
            .map(|s| s.has_overrides)
            .unwrap_or(false);
        let has_active_overrides = self
            .active_state
            .as_ref()
            .map(|s| s.has_overrides)
            .unwrap_or(false);

        let is_interactive = self.role == Some(zenthra_core::Role::Button)
            || self.interactive
            || self.draggable_window
            || self.scroll_x
            || self.scroll_y
            || self.cursor.is_some()
            || has_hover_overrides
            || has_active_overrides;

        let container_active = if self.ui.mouse_down {
            if self.ui.active_widget_id == Some(id) {
                true
            } else if self.ui.active_widget_id.is_none() && raw_hover && is_interactive {
                self.ui.active_widget_id = Some(id);
                true
            } else {
                false
            }
        } else {
            false
        };

        let (scroll_x, scroll_y) = if self.scroll_x || self.scroll_y {
            let (mut sx, mut sy) = *self.ui.scroll_state.get(&id).unwrap_or(&(0.0, 0.0));

            let can_scroll = !self.ui.resize_active
                && self
                    .ui
                    .active_drag
                    .as_ref()
                    .map(|d| d.id == id)
                    .unwrap_or(true);
            let scroll_target_hovered = actual_w > 0.0
                && actual_h > 0.0
                && mouse_in_parent
                && self
                    .ui
                    .mouse_in_rect(actual_ox, actual_oy, actual_w, actual_h)
                && !self.ui.is_occluded(id, self.ui.mouse_x, self.ui.mouse_y);

            if scroll_target_hovered && can_scroll {
                let mut any_scroll_consumed = false;
                let mut events = std::mem::take(&mut self.ui.input_events);
                events.retain(|event| {
                    let mut keep = true;
                    if let zenthra_platform::event::PlatformEvent::MouseWheel {
                        delta_y,
                        delta_x,
                        ..
                    }
                    | zenthra_platform::event::PlatformEvent::TouchScroll {
                        delta_y,
                        delta_x,
                        ..
                    } = event
                    {
                        let mut consumed = false;
                        let step_y = *delta_y;
                        let step_x = *delta_x;
                        if self.scroll_y && *delta_y != 0.0 {
                            let can_up = sy > 0.0 && *delta_y > 0.0;
                            let can_down = sy < max_sy && *delta_y < 0.0;
                            if can_up || can_down {
                                sy -= step_y;
                            }
                            consumed = true;
                        }
                        if self.scroll_x && *delta_x != 0.0 {
                            let can_left = sx > 0.0 && *delta_x > 0.0;
                            let can_right = sx < max_sx && *delta_x < 0.0;
                            if can_left || can_right {
                                sx -= step_x;
                            }
                            consumed = true;
                        }
                        // Fallback: standard vertical wheel scrolls horizontal-only viewports (if allowed)
                        if self.scroll_x && !self.scroll_y && *delta_y != 0.0 && *delta_x == 0.0 {
                            let can_left = sx > 0.0 && *delta_y > 0.0;
                            let can_right = sx < max_sx && *delta_y < 0.0;
                            if can_left || can_right {
                                sx -= step_y;
                            }
                            consumed = true;
                        }
                        if consumed {
                            keep = false;
                            any_scroll_consumed = true;
                            self.ui.needs_redraw = true;
                        }
                    }
                    keep
                });
                self.ui.input_events = events;
                if any_scroll_consumed && self.ui.active_drag.is_none() {
                    self.ui.active_widget_id = None;
                }
            }

            sx = sx.clamp(0.0, max_sx);
            sy = sy.clamp(0.0, max_sy);

            self.ui.scroll_state.insert(id, (sx, sy));
            (sx, sy)
        } else {
            (0.0, 0.0)
        };

        let clip = [ox, oy, w, h];

        // Glassmorphism/Custom Shaders: emit draw command before background
        let filter_draw = if self.ui.disable_backdrop_blur {
            None
        } else if let Some(ref filter) = self.backdrop_filter {
            let mut blur_radius = 0.0;
            let mut blur_type = zenthra_core::style::blur::Type::Normal;
            let mut brightness = 1.0;
            let mut saturation = 1.0;
            let mut contrast = 1.0;
            let mut opacity = 1.0;

            for f in &filter.filters {
                match f {
                    zenthra_core::Filter::Blur(r, t) => {
                        blur_radius = *r;
                        blur_type = *t;
                    }
                    zenthra_core::Filter::Opacity(o) => {
                        opacity = *o;
                    }
                    zenthra_core::Filter::Saturate(s) => {
                        saturation = *s;
                    }
                    zenthra_core::Filter::Brightness(b) => {
                        brightness = *b;
                    }
                    zenthra_core::Filter::Contrast(c) => {
                        contrast = *c;
                    }
                }
            }

            if blur_radius > 0.0 {
                Some(crate::ui::BackdropBlurDraw {
                    x: ox,
                    y: oy,
                    width: w,
                    height: h,
                    radius: self.style.gpu_radius(),
                    blur_radius,
                    clip_rect: clip,
                    brightness,
                    saturation,
                    contrast,
                    opacity,
                    blur_type,
                })
            } else {
                None
            }
        } else if let Some(blur_radius) = self.backdrop_blur {
            Some(crate::ui::BackdropBlurDraw {
                x: ox,
                y: oy,
                width: w,
                height: h,
                radius: self.style.gpu_radius(),
                blur_radius,
                clip_rect: clip,
                brightness: 1.12,
                saturation: 1.20,
                contrast: 1.0,
                opacity: 1.0,
                blur_type: zenthra_core::style::blur::Type::Glassmorphism, // fallback
            })
        } else {
            None
        };

        let push_overlay =
            self.is_overlay && !self.ui.skip_clip_stack.last().cloned().unwrap_or(false);

        let has_backdrop_blur = filter_draw.is_some();
        if let Some(shader_id) = self.post_process_shader {
            let blur_radius = if let Some(ref filter) = self.backdrop_filter {
                let mut r = 0.0;
                for f in &filter.filters {
                    if let zenthra_core::Filter::Blur(radius, _) = f {
                        r = *radius;
                    }
                }
                Some(r)
            } else {
                None
            }
            .or(self.backdrop_blur)
            .unwrap_or(0.0);
            let cp = crate::ui::CustomPostProcessDraw {
                x: ox,
                y: oy,
                width: w,
                height: h,
                radius: self.style.gpu_radius(),
                blur_radius,
                shader_id,
                clip_rect: clip,
                params: self.post_process_params,
            };
            if push_overlay {
                self.ui.overlays.push(DrawCommand::CustomPostProcess(cp));
            } else {
                self.ui.draws.push(DrawCommand::CustomPostProcess(cp));
            }
        } else if let Some(bd) = filter_draw {
            if push_overlay {
                self.ui.overlays.push(DrawCommand::BackdropBlur(bd));
            } else {
                self.ui.draws.push(DrawCommand::BackdropBlur(bd));
            }
        }

        // Background, Border & Shadow (Single source via BoxStyleExt)
        let mut my_blocks_pointer = self.is_overlay
            || self.interactive
            || self.role == Some(zenthra_core::Role::Button)
            || has_backdrop_blur
            || self.post_process_shader.is_some();
        {
            let active_overrides = self.active_state.as_ref();
            let hover_overrides = self.hover_state.as_ref();

            let (effective_bg, effective_bw, effective_bc, final_scale) = if container_active {
                let act_bg = active_overrides.and_then(|o| o.style.bg.as_ref());
                let act_bw = active_overrides
                    .map(|o| o.style.border_width())
                    .filter(|&w| w > 0.0);
                let act_bc = active_overrides.and_then(|o| o.style.border_color());
                let act_scale = active_overrides
                    .map(|o| o.scale)
                    .filter(|&s| (s - 1.0).abs() > f32::EPSILON)
                    .unwrap_or(1.0);

                (
                    act_bg
                        .or(hover_overrides.and_then(|o| o.style.bg.as_ref()))
                        .or(self.style.bg.as_ref()),
                    act_bw
                        .or(hover_overrides
                            .map(|o| o.style.border_width())
                            .filter(|&w| w > 0.0))
                        .unwrap_or(border_width),
                    act_bc
                        .or(hover_overrides.and_then(|o| o.style.border_color()))
                        .or(border_color),
                    act_scale,
                )
            } else if container_hover {
                let hov_bg = hover_overrides.and_then(|o| o.style.bg.as_ref());
                let hov_bw = hover_overrides
                    .map(|o| o.style.border_width())
                    .filter(|&w| w > 0.0);
                let hov_bc = hover_overrides.and_then(|o| o.style.border_color());
                let hov_scale = hover_overrides
                    .map(|o| o.scale)
                    .filter(|&s| (s - 1.0).abs() > f32::EPSILON)
                    .unwrap_or(1.0);

                (
                    hov_bg.or(self.style.bg.as_ref()),
                    hov_bw.unwrap_or(border_width),
                    hov_bc.or(border_color),
                    hov_scale,
                )
            } else {
                (self.style.bg.as_ref(), border_width, border_color, 1.0)
            };

            if effective_bg.is_some_and(crate::ui::bg_is_visible) {
                my_blocks_pointer = true;
            }

            if let Some(rect_inst) = self.style.build_rect_styled(
                ox,
                oy,
                w,
                h,
                effective_bg,
                effective_bc,
                Some(effective_bw),
                final_scale,
            ) {
                if push_overlay {
                    self.ui.overlays.push(DrawCommand::Rect(RectDraw {
                        instance: rect_inst,
                    }));
                } else {
                    self.ui.draws.push(DrawCommand::Rect(RectDraw {
                        instance: rect_inst,
                    }));
                }
            }
        }

        // Final Translation pass (Always run to keep cache in sync)
        for (i, (start, end)) in self.child_ranges.iter().enumerate() {
            if i >= target_positions.len() {
                break;
            }
            let (tx, ty) = target_positions[i];

            let (origin_x, origin_y) = self.child_origins.get(i).copied().unwrap_or_else(|| {
                self.children_draws
                    .get(*start)
                    .map(|d| draw_origin(d))
                    .unwrap_or((
                        ox + padding_left + border_width,
                        oy + padding_top + border_width,
                    ))
            });

            let dx = tx - origin_x;
            let dy = ty - origin_y;

            let final_dx = dx - scroll_x;
            let final_dy = dy - scroll_y;

            // Shift visual commands
            for draw in &mut self.children_draws[*start..*end] {
                offset_draw(draw, final_dx, final_dy);
                if self.scroll_x || self.scroll_y || actual_clip {
                    set_clip(draw, clip);
                }
            }

            // Shift and clip HitSurfaces symmetrically with visual draws
            if let Some(&(hs, he)) = child_hit_ranges.get(i) {
                let clip_rect = zenthra_core::Rect::new(clip[0], clip[1], clip[2], clip[3]);
                for hit in &mut children_hits[hs..he] {
                    hit.rect.origin.x += final_dx;
                    hit.rect.origin.y += final_dy;
                    hit.clip_rect.origin.x += final_dx;
                    hit.clip_rect.origin.y += final_dy;
                    if self.scroll_x || self.scroll_y || actual_clip {
                        hit.clip_rect = crate::ui::intersect_rect_pair(hit.clip_rect, clip_rect);
                    }
                }
            }

            // Shift IDs RECURSIVELY (Layout shift and live scroll delta)
            let delta_sx = scroll_x - sx;
            let delta_sy = scroll_y - sy;
            if let Some(&(ids_start, ids_end)) = child_id_ranges.get(i) {
                for j in ids_start..ids_end {
                    let cid = child_ids_only[j];
                    if let Some((rect, _)) = self.ui.next_layout_cache.get_mut(&cid) {
                        rect.origin.x += dx;
                        rect.origin.y += dy;
                    }
                    if let Some(rect) = self.ui.next_screen_layout_cache.get_mut(&cid) {
                        rect.origin.x += dx - delta_sx;
                        rect.origin.y += dy - delta_sy;
                    }
                }
            }
        }

        if self.draggable_window && container_active {
            let is_interactive_hovered =
                self.ui.semantic_nodes.iter().any(|node| match node.role {
                    zenthra_core::Role::Button
                    | zenthra_core::Role::Link
                    | zenthra_core::Role::CheckBox
                    | zenthra_core::Role::RadioButton
                    | zenthra_core::Role::TextInput
                    | zenthra_core::Role::TextArea
                    | zenthra_core::Role::Slider
                    | zenthra_core::Role::Switch
                    | zenthra_core::Role::Menu => {
                        if let Some(rect) = self
                            .ui
                            .screen_layout_cache
                            .get(&node.id)
                            .or_else(|| self.ui.next_screen_layout_cache.get(&node.id))
                        {
                            rect.contains(zenthra_core::Point::new(
                                self.ui.mouse_x,
                                self.ui.mouse_y,
                            ))
                        } else {
                            false
                        }
                    }
                    _ => false,
                });

            if !is_interactive_hovered {
                self.ui.drag();
            }
        }

        // Flush children draws to parent
        let push_overlay =
            self.is_overlay && !self.ui.skip_clip_stack.last().cloned().unwrap_or(false);
        let my_hit_layer = if push_overlay || !self.ui.skip_clip_stack.is_empty() {
            1
        } else {
            0
        };
        let my_surface = crate::ui::HitSurface {
            id,
            z_index: my_effective_z,
            layer: my_hit_layer,
            rect: zenthra_core::Rect::new(ox, oy, w, h),
            clip_rect: zenthra_core::Rect::new(-100000.0, -100000.0, 2000000.0, 2000000.0),
            subtree_count: 1 + children_hits.len(),
            blocks_pointer: my_blocks_pointer,
        };
        if push_overlay {
            self.ui.overlay_hit_surfaces.push(my_surface);
            self.ui.overlay_hit_surfaces.extend(children_hits);
        } else {
            self.ui.draw_hit_surfaces.push(my_surface);
            self.ui.draw_hit_surfaces.extend(children_hits);
        }
        for draw in self.children_draws.drain(..) {
            if push_overlay {
                self.ui.overlays.push(draw);
            } else {
                self.ui.draws.push(draw);
            }
        }

        // --- Visual Scrollbars & Dragging ---
        if self.scroll_x || self.scroll_y {
            let bar_thickness = 4.0;
            let bar_margin = 2.0;

            // Vertical Scrollbar
            if self.show_scrollbars && self.scroll_y && max_sy > 0.0 {
                let thumb_h = (h / (content_h + padding_top + padding_bottom)) * h;
                let thumb_h = thumb_h.max(20.0);
                let scroll_ratio = scroll_y / max_sy;
                let is_hover = !self.ui.resize_active
                    && mouse_in_parent
                    && self.ui.mouse_in_rect(
                        actual_ox + w - bar_thickness - bar_margin - 2.0,
                        actual_oy + (h - thumb_h) * scroll_ratio,
                        bar_thickness + 4.0,
                        thumb_h,
                    )
                    && !self.ui.is_occluded(id, self.ui.mouse_x, self.ui.mouse_y);
                let is_dragging = !self.ui.resize_active
                    && self
                        .ui
                        .active_drag
                        .as_ref()
                        .map(|d| d.id == id && d.start_mouse <= -1000.0)
                        .unwrap_or(false);

                // Handle Drag Y
                if !self.ui.resize_active && self.ui.clicked && is_hover {
                    self.ui.active_drag = Some(crate::ui::ScrollDrag {
                        id,
                        start_mouse: -1000.0 - self.ui.mouse_y,
                        start_scroll: scroll_y,
                    });
                }

                if let Some(drag) = &self.ui.active_drag {
                    if !self.ui.resize_active && drag.id == id && drag.start_mouse <= -1000.0 {
                        let current_marker = -1000.0 - self.ui.mouse_y;
                        let delta = drag.start_mouse - current_marker;
                        let scroll_range = h - thumb_h;
                        if scroll_range > 0.0 {
                            let new_sy = (drag.start_scroll + (delta / scroll_range) * max_sy)
                                .clamp(0.0, max_sy);
                            self.ui.scroll_state.insert(id, (scroll_x, new_sy));
                            self.ui.needs_redraw = true;
                        }
                    }
                }

                {
                    let color = if is_hover || is_dragging {
                        Color::rgba(1.0, 1.0, 1.0, 0.5)
                    } else if container_hover && !self.ui.resize_active {
                        Color::rgba(1.0, 1.0, 1.0, 0.2)
                    } else {
                        Color::rgba(1.0, 1.0, 1.0, 0.1)
                    };

                    // Use layout coordinates (ox, oy) for drawing so they are shifted by parents correctly.
                    // But interaction uses actual_ox/actual_oy (screen space).
                    let visual_thumb_x = ox + w - bar_thickness - bar_margin - border_width;
                    let visual_thumb_y = oy + (h - thumb_h) * scroll_ratio;

                    let draw = crate::ui::DrawCommand::OverlayRect(crate::ui::OverlayRectDraw {
                        x: visual_thumb_x,
                        y: visual_thumb_y,
                        width: bar_thickness,
                        height: thumb_h,
                        color,
                        clip: [ox, oy, w, h],
                    });
                    if push_overlay {
                        self.ui.overlays.push(draw);
                    } else {
                        self.ui.draws.push(draw);
                    }
                }
            }

            // Horizontal Scrollbar
            if self.show_scrollbars && self.scroll_x && max_sx > 0.0 {
                let thumb_w = (w / (content_w + padding_left + padding_right)) * w;
                let thumb_w = thumb_w.max(20.0);
                let scroll_ratio = scroll_x / max_sx;
                let is_hover = !self.ui.resize_active
                    && mouse_in_parent
                    && self.ui.mouse_in_rect(
                        actual_ox + (w - thumb_w) * scroll_ratio,
                        actual_oy + h - bar_thickness - bar_margin - 2.0,
                        thumb_w,
                        bar_thickness + 4.0,
                    )
                    && !self.ui.is_occluded(id, self.ui.mouse_x, self.ui.mouse_y);
                let is_dragging = !self.ui.resize_active
                    && self
                        .ui
                        .active_drag
                        .as_ref()
                        .map(|d| d.id == id && d.start_mouse > -1000.0)
                        .unwrap_or(false);

                if !self.ui.resize_active && self.ui.clicked && is_hover {
                    self.ui.active_drag = Some(crate::ui::ScrollDrag {
                        id,
                        start_mouse: self.ui.mouse_x,
                        start_scroll: scroll_x,
                    });
                }

                if let Some(drag) = &self.ui.active_drag {
                    if !self.ui.resize_active && drag.id == id && drag.start_mouse > -1000.0 {
                        let delta = self.ui.mouse_x - drag.start_mouse;
                        let scroll_range = w - thumb_w;
                        if scroll_range > 0.0 {
                            let new_sx = (drag.start_scroll + (delta / scroll_range) * max_sx)
                                .clamp(0.0, max_sx);
                            let (_, current_sy) =
                                *self.ui.scroll_state.get(&id).unwrap_or(&(0.0, 0.0));
                            self.ui.scroll_state.insert(id, (new_sx, current_sy));
                            self.ui.needs_redraw = true;
                        }
                    }
                }

                {
                    let color = if is_hover || is_dragging {
                        Color::rgba(1.0, 1.0, 1.0, 0.5)
                    } else if container_hover && !self.ui.resize_active {
                        Color::rgba(1.0, 1.0, 1.0, 0.2)
                    } else {
                        Color::rgba(1.0, 1.0, 1.0, 0.1)
                    };

                    let visual_thumb_x = ox + (w - thumb_w) * scroll_ratio;
                    let visual_thumb_y = oy + h - bar_thickness - bar_margin - border_width;

                    let draw = crate::ui::DrawCommand::OverlayRect(crate::ui::OverlayRectDraw {
                        x: visual_thumb_x,
                        y: visual_thumb_y,
                        width: thumb_w,
                        height: bar_thickness,
                        color,
                        clip: [ox, oy, w, h],
                    });
                    if push_overlay {
                        self.ui.overlays.push(draw);
                    } else {
                        self.ui.draws.push(draw);
                    }
                }
            }
        }

        // Bubble IDs up to parent's scope
        self.ui.id_log.extend(child_ids_only);

        if !self.is_absolute {
            self.ui.hit_recorded_by_container = true;
            self.ui.advance(
                w + margin_left + margin_right,
                h + margin_top + margin_bottom,
                draw_start,
            );
        }

        // Dispatch events
        self.ui
            .dispatch_event(id, crate::ui::WidgetEvent::Hover(container_hover));

        if self.ui.clicked && container_hover {
            self.ui.dispatch_event(id, crate::ui::WidgetEvent::Click);
        }

        let events = std::mem::take(&mut self.ui.input_events);
        for event in &events {
            if let zenthra_platform::event::PlatformEvent::MouseWheel { delta_x, delta_y }
            | zenthra_platform::event::PlatformEvent::TouchScroll { delta_x, delta_y } = event
            {
                if container_hover {
                    self.ui
                        .dispatch_event(id, crate::ui::WidgetEvent::Scroll(*delta_x, *delta_y));
                }
            }
        }
        self.ui.input_events = events;

        zenthra_core::Response {
            clicked: self.ui.clicked && container_hover,
            hovered: container_hover,
            pressed: container_active,
            submitted: false,
            changed: false,
        }
    }

    fn layout_no_wrap(
        &self,
        ox: f32,
        oy: f32,
        inner_w: f32,
        inner_h: f32,
        targets: &mut [(f32, f32)],
    ) -> (f32, f32) {
        let n = self.child_sizes.len();
        if n == 0 {
            return (0.0, 0.0);
        }

        let (content_w, content_h) = match self.direction {
            Direction::Row => {
                let w = self.child_sizes.iter().map(|(w, _)| w).sum::<f32>()
                    + self.gap * (n.saturating_sub(1)) as f32;
                let h = self
                    .child_sizes
                    .iter()
                    .map(|(_, h)| *h)
                    .fold(0.0f32, f32::max);
                (w, h)
            }
            Direction::Column => {
                let w = self
                    .child_sizes
                    .iter()
                    .map(|(w, _)| *w)
                    .fold(0.0f32, f32::max);
                let h = self.child_sizes.iter().map(|(_, h)| h).sum::<f32>()
                    + self.gap * (n.saturating_sub(1)) as f32;
                (w, h)
            }
            Direction::Stack => {
                let w = self
                    .child_sizes
                    .iter()
                    .map(|(w, _)| *w)
                    .fold(0.0f32, f32::max);
                let h = self
                    .child_sizes
                    .iter()
                    .map(|(_, h)| *h)
                    .fold(0.0f32, f32::max);
                (w, h)
            }
        };

        let real_w = if self.style.width.is_some() || self.style.fill_x {
            inner_w
        } else {
            content_w
        };
        let real_h = if self.style.height.is_some() || self.style.fill_y {
            inner_h
        } else {
            content_h
        };

        match self.target_halign_valign(ox, oy, real_w, real_h, content_w, content_h, targets) {
            (w, h) => (w, h),
        }
    }

    fn target_halign_valign(
        &self,
        ox: f32,
        oy: f32,
        real_w: f32,
        real_h: f32,
        content_w: f32,
        content_h: f32,
        targets: &mut [(f32, f32)],
    ) -> (f32, f32) {
        let padding_left = self.style.padding.left;
        let padding_top = self.style.padding.top;
        let border_width = self.style.border_width();
        let n = self.child_sizes.len();
        match self.direction {
            Direction::Row => {
                let extra = (real_w - content_w).max(0.0);
                let mut cx = ox
                    + padding_left
                    + border_width
                    + match self.halign {
                        Align::Left => 0.0,
                        Align::Center => extra / 2.0,
                        Align::Right => extra,
                        Align::SpaceBetween => 0.0,
                        Align::SpaceAround => extra / (n as f32 * 2.0),
                        _ => 0.0,
                    };
                let gap = match self.halign {
                    Align::SpaceBetween if n > 1 => extra / (n - 1) as f32,
                    Align::SpaceAround => extra / n as f32,
                    _ => self.gap,
                };
                for (i, (cw, ch)) in self.child_sizes.iter().enumerate() {
                    let cy = oy
                        + padding_top
                        + border_width
                        + match self.valign {
                            Align::Top => 0.0,
                            Align::Center => (real_h - ch) / 2.0,
                            Align::Bottom => real_h - ch,
                            _ => 0.0,
                        };
                    targets[i] = (cx, cy);
                    cx += cw + gap;
                }
            }
            Direction::Column => {
                let extra = (real_h - content_h).max(0.0);
                let mut cy = oy
                    + padding_top
                    + border_width
                    + match self.valign {
                        Align::Top => 0.0,
                        Align::Center => extra / 2.0,
                        Align::Bottom => extra,
                        Align::SpaceBetween => 0.0,
                        Align::SpaceAround => extra / (n as f32 * 2.0),
                        _ => 0.0,
                    };
                let gap = match self.valign {
                    Align::SpaceBetween if n > 1 => extra / (n - 1) as f32,
                    Align::SpaceAround => extra / n as f32,
                    _ => self.gap,
                };
                for (i, (cw, ch)) in self.child_sizes.iter().enumerate() {
                    let cx = ox
                        + padding_left
                        + border_width
                        + match self.halign {
                            Align::Left => 0.0,
                            Align::Center => (real_w - cw) / 2.0,
                            Align::Right => real_w - cw,
                            _ => 0.0,
                        };
                    targets[i] = (cx, cy);
                    cy += ch + gap;
                }
            }
            Direction::Stack => {
                for (i, (cw, ch)) in self.child_sizes.iter().enumerate() {
                    let cx = ox
                        + padding_left
                        + border_width
                        + match self.halign {
                            Align::Center => (real_w - cw).max(0.0) / 2.0,
                            Align::Right => real_w - cw,
                            _ => 0.0,
                        };
                    let cy = oy
                        + padding_top
                        + border_width
                        + match self.valign {
                            Align::Center => (real_h - ch).max(0.0) / 2.0,
                            Align::Bottom => real_h - ch,
                            _ => 0.0,
                        };
                    targets[i] = (cx, cy);
                }
            }
        }
        (content_w, content_h)
    }

    fn layout_wrap(
        &self,
        ox: f32,
        oy: f32,
        inner_w: f32,
        inner_h: f32,
        targets: &mut [(f32, f32)],
    ) -> (f32, f32) {
        let padding_left = self.style.padding.left;
        let padding_top = self.style.padding.top;
        let border_width = self.style.border_width();
        let has_width = self.style.width.is_some() || self.style.fill_x;
        let has_height = self.style.height.is_some() || self.style.fill_y;

        let n = self.child_sizes.len();
        if n == 0 {
            return (0.0, 0.0);
        }

        let (main_reversed, cross_reversed) = match self.wrap {
            Wrap::Wrap | Wrap::Auto => (false, false),
            Wrap::WrapReverse => (false, true),
            Wrap::RightToLeft => (true, false),
            Wrap::RightToLeftReverse => (true, true),
            _ => (false, false),
        };

        match self.direction {
            Direction::Row => {
                let mut rows: Vec<Vec<usize>> = Vec::new();
                let mut current_row = Vec::new();
                let mut row_w = 0.0f32;

                for (i, (cw, _)) in self.child_sizes.iter().enumerate() {
                    let needed = if current_row.is_empty() {
                        *cw
                    } else {
                        row_w + self.gap + cw
                    };
                    if needed > inner_w && !current_row.is_empty() {
                        rows.push(std::mem::take(&mut current_row));
                        current_row.push(i);
                        row_w = *cw;
                    } else {
                        current_row.push(i);
                        row_w = needed;
                    }
                }
                if !current_row.is_empty() {
                    rows.push(current_row);
                }

                let row_heights: Vec<f32> = rows
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|&i| self.child_sizes[i].1)
                            .fold(0.0f32, f32::max)
                    })
                    .collect();

                let total_h = row_heights.iter().sum::<f32>()
                    + self.gap * (rows.len().saturating_sub(1)) as f32;
                let max_row_w = rows
                    .iter()
                    .map(|row| {
                        row.iter().map(|&i| self.child_sizes[i].0).sum::<f32>()
                            + self.gap * (row.len().saturating_sub(1)) as f32
                    })
                    .fold(0.0f32, f32::max);

                let real_h = if has_height { inner_h } else { total_h };
                let real_w = if has_width { inner_w } else { max_row_w };

                let mut cy = if cross_reversed {
                    oy + padding_top
                        + border_width
                        + match self.valign {
                            Align::Top => total_h,
                            Align::Center => (real_h + total_h) / 2.0,
                            Align::Bottom => real_h,
                            _ => total_h,
                        }
                } else {
                    oy + padding_top
                        + border_width
                        + match self.valign {
                            Align::Center => (real_h - total_h).max(0.0) / 2.0,
                            Align::Bottom => (real_h - total_h).max(0.0),
                            _ => 0.0,
                        }
                };

                for (ri, row) in rows.iter().enumerate() {
                    let row_h = row_heights[ri];
                    let row_content_w = row.iter().map(|&i| self.child_sizes[i].0).sum::<f32>()
                        + self.gap * (row.len().saturating_sub(1)) as f32;
                    let extra = (real_w - row_content_w).max(0.0);
                    if cross_reversed {
                        cy -= row_h;
                    }

                    let mut cx = if main_reversed {
                        ox + padding_left
                            + border_width
                            + match self.halign {
                                Align::Left => row_content_w,
                                Align::Center => (real_w + row_content_w) / 2.0,
                                Align::Right => real_w,
                                _ => row_content_w,
                            }
                    } else {
                        ox + padding_left
                            + border_width
                            + match self.halign {
                                Align::Left => 0.0,
                                Align::Center => extra / 2.0,
                                Align::Right => extra,
                                Align::SpaceBetween => 0.0,
                                Align::SpaceAround => extra / (row.len() as f32 * 2.0),
                                _ => 0.0,
                            }
                    };

                    let gap = match self.halign {
                        Align::SpaceBetween if row.len() > 1 && !main_reversed => {
                            extra / (row.len() - 1) as f32
                        }
                        Align::SpaceAround if !main_reversed => extra / row.len() as f32,
                        _ => self.gap,
                    };

                    for &ci in row {
                        let (cw, ch) = self.child_sizes[ci];
                        if main_reversed {
                            cx -= cw;
                        }
                        let child_y = cy
                            + match self.valign {
                                Align::Center => (row_h - ch) / 2.0,
                                Align::Bottom => row_h - ch,
                                _ => 0.0,
                            };
                        targets[ci] = (cx, child_y);
                        if main_reversed {
                            cx -= gap;
                        } else {
                            cx += cw + gap;
                        }
                    }
                    if cross_reversed {
                        cy -= self.gap;
                    } else {
                        cy += row_h + self.gap;
                    }
                }
                (max_row_w, total_h)
            }
            Direction::Column => {
                let mut cols: Vec<Vec<usize>> = Vec::new();
                let mut current_col = Vec::new();
                let mut col_h = 0.0f32;

                for (i, (_, ch)) in self.child_sizes.iter().enumerate() {
                    let needed = if current_col.is_empty() {
                        *ch
                    } else {
                        col_h + self.gap + ch
                    };
                    if needed > inner_h && !current_col.is_empty() {
                        cols.push(std::mem::take(&mut current_col));
                        current_col.push(i);
                        col_h = *ch;
                    } else {
                        current_col.push(i);
                        col_h = needed;
                    }
                }
                if !current_col.is_empty() {
                    cols.push(current_col);
                }

                let col_widths: Vec<f32> = cols
                    .iter()
                    .map(|col| {
                        col.iter()
                            .map(|&i| self.child_sizes[i].0)
                            .fold(0.0f32, f32::max)
                    })
                    .collect();

                let total_w = col_widths.iter().sum::<f32>()
                    + self.gap * (cols.len().saturating_sub(1)) as f32;
                let max_col_h = cols
                    .iter()
                    .map(|col| {
                        col.iter().map(|&i| self.child_sizes[i].1).sum::<f32>()
                            + self.gap * (col.len().saturating_sub(1)) as f32
                    })
                    .fold(0.0f32, f32::max);

                let real_w = if has_width { inner_w } else { total_w };
                let real_h = if has_height { inner_h } else { max_col_h };

                let mut cx = if cross_reversed {
                    ox + padding_left
                        + border_width
                        + match self.halign {
                            Align::Left => total_w,
                            Align::Center => (real_w + total_w) / 2.0,
                            Align::Right => real_w,
                            _ => total_w,
                        }
                } else {
                    ox + padding_left
                        + border_width
                        + match self.halign {
                            Align::Center => (real_w - total_w).max(0.0) / 2.0,
                            Align::Right => (real_w - total_w).max(0.0),
                            _ => 0.0,
                        }
                };

                for (ci_idx, col) in cols.iter().enumerate() {
                    let col_w = col_widths[ci_idx];
                    let col_content_h = col.iter().map(|&i| self.child_sizes[i].1).sum::<f32>()
                        + self.gap * (col.len().saturating_sub(1)) as f32;
                    let extra = (real_h - col_content_h).max(0.0);
                    if cross_reversed {
                        cx -= col_w;
                    }

                    let mut cy = if main_reversed {
                        oy + padding_top
                            + border_width
                            + match self.valign {
                                Align::Top => col_content_h,
                                Align::Center => (real_h + col_content_h) / 2.0,
                                Align::Bottom => real_h,
                                _ => col_content_h,
                            }
                    } else {
                        oy + padding_top
                            + border_width
                            + match self.valign {
                                Align::Top => 0.0,
                                Align::Center => extra / 2.0,
                                Align::Bottom => extra,
                                Align::SpaceBetween => 0.0,
                                Align::SpaceAround => extra / (col.len() as f32 * 2.0),
                                _ => 0.0,
                            }
                    };

                    let gap = match self.valign {
                        Align::SpaceBetween if col.len() > 1 && !main_reversed => {
                            extra / (col.len() - 1) as f32
                        }
                        Align::SpaceAround if !main_reversed => extra / col.len() as f32,
                        _ => self.gap,
                    };

                    for &ci in col {
                        let (cw, ch) = self.child_sizes[ci];
                        if main_reversed {
                            cy -= ch;
                        }
                        let child_x = cx
                            + match self.halign {
                                Align::Center => (col_w - cw) / 2.0,
                                Align::Right => col_w - cw,
                                _ => 0.0,
                            };
                        targets[ci] = (child_x, cy);
                        if main_reversed {
                            cy -= gap;
                        } else {
                            cy += ch + gap;
                        }
                    }
                    if cross_reversed {
                        cx -= self.gap;
                    } else {
                        cx += col_w + self.gap;
                    }
                }
                (total_w, max_col_h)
            }
            Direction::Stack => {
                let w = self
                    .child_sizes
                    .iter()
                    .map(|(w, _)| *w)
                    .fold(0.0f32, f32::max);
                let h = self
                    .child_sizes
                    .iter()
                    .map(|(_, h)| *h)
                    .fold(0.0f32, f32::max);
                for (i, (cw, ch)) in self.child_sizes.iter().enumerate() {
                    let cx = ox
                        + padding_left
                        + border_width
                        + match self.halign {
                            Align::Center => (inner_w - cw).max(0.0) / 2.0,
                            Align::Right => inner_w - cw,
                            _ => 0.0,
                        };
                    let cy = oy
                        + padding_top
                        + border_width
                        + match self.valign {
                            Align::Center => (inner_h - ch).max(0.0) / 2.0,
                            Align::Bottom => inner_h - ch,
                            _ => 0.0,
                        };
                    targets[i] = (cx, cy);
                }
                (w, h)
            }
        }
    }
}

/// Offset a draw command's position and its clipping rect by (dx, dy).
pub(crate) fn offset_draw(cmd: &mut DrawCommand, dx: f32, dy: f32) {
    match cmd {
        DrawCommand::Rect(r) => {
            r.instance.pos[0] += dx;
            r.instance.pos[1] += dy;
            // Translate the widget's internal clip rect so it stays with the widget
            r.instance.clip_rect[0] += dx;
            r.instance.clip_rect[1] += dy;
        }
        DrawCommand::Text(t) => {
            t.pos[0] += dx;
            t.pos[1] += dy;
            t.clip[0] += dx;
            t.clip[1] += dy;
        }
        DrawCommand::OverlayRect(c) => {
            c.x += dx;
            c.y += dy;
            c.clip[0] += dx;
            c.clip[1] += dy;
        }
        DrawCommand::Image(i) => {
            i.instance.pos[0] += dx;
            i.instance.pos[1] += dy;
            i.instance.clip_rect[0] += dx;
            i.instance.clip_rect[1] += dy;
        }
        DrawCommand::BackdropBlur(b) => {
            b.x += dx;
            b.y += dy;
            b.clip_rect[0] += dx;
            b.clip_rect[1] += dy;
        }
        DrawCommand::CustomPostProcess(b) => {
            b.x += dx;
            b.y += dy;
            b.clip_rect[0] += dx;
            b.clip_rect[1] += dy;
        }
        DrawCommand::CustomRender(c) => {
            c.rect[0] += dx;
            c.rect[1] += dy;
            c.clip_rect[0] += dx;
            c.clip_rect[1] += dy;
        }
    }
}

fn draw_origin(cmd: &DrawCommand) -> (f32, f32) {
    match cmd {
        DrawCommand::Rect(r) => (r.instance.pos[0], r.instance.pos[1]),
        DrawCommand::Text(t) => (t.pos[0], t.pos[1]),
        DrawCommand::OverlayRect(c) => (c.x, c.y),
        DrawCommand::Image(i) => (i.instance.pos[0], i.instance.pos[1]),
        DrawCommand::BackdropBlur(b) => (b.x, b.y),
        DrawCommand::CustomPostProcess(b) => (b.x, b.y),
        DrawCommand::CustomRender(c) => (c.rect[0], c.rect[1]),
    }
}

fn set_clip(cmd: &mut DrawCommand, clip: [f32; 4]) {
    match cmd {
        DrawCommand::Rect(r) => r.instance.clip_rect = intersect_rects(r.instance.clip_rect, clip),
        DrawCommand::Text(t) => t.clip = intersect_rects(t.clip, clip),
        DrawCommand::OverlayRect(c) => c.clip = intersect_rects(c.clip, clip),
        DrawCommand::Image(i) => i.instance.clip_rect = intersect_rects(i.instance.clip_rect, clip),
        DrawCommand::BackdropBlur(b) => b.clip_rect = intersect_rects(b.clip_rect, clip),
        DrawCommand::CustomPostProcess(b) => b.clip_rect = intersect_rects(b.clip_rect, clip),
        DrawCommand::CustomRender(c) => c.clip_rect = intersect_rects(c.clip_rect, clip),
    }
}

fn intersect_rects(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x1 = a[0].max(b[0]);
    let y1 = a[1].max(b[1]);
    let x2 = (a[0] + a[2]).min(b[0] + b[2]);
    let y2 = (a[1] + a[3]).min(b[1] + b[3]);

    let w = (x2 - x1).max(0.0);
    let h = (y2 - y1).max(0.0);

    [x1, y1, w, h]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn test_container_box_style_unification() {
        let mut scroll_state = HashMap::new();
        let mut cursor_state = HashMap::new();
        let mut interaction_state = HashMap::new();
        let layout_cache = HashMap::new();
        let mut next_layout_cache = HashMap::new();
        let screen_layout_cache = HashMap::new();
        let mut next_screen_layout_cache = HashMap::new();
        let widget_window_map = HashMap::new();
        let mut next_widget_window_map = HashMap::new();
        let image_sizes = HashMap::new();

        let mut ui = Ui::new(
            800,
            600,
            1.0,
            None,
            Vec::new(),
            None,
            (0.0, 0.0),
            false,
            &mut scroll_state,
            &mut cursor_state,
            &mut interaction_state,
            None,
            None,
            false,
            false,
            0.0,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
            &widget_window_map,
            &mut next_widget_window_map,
            &image_sizes,
        );

        // 1. Inherent/Styleable builder methods write directly to self.style
        let c = ui
            .container()
            .bg(Color::RED)
            .border((Color::BLUE, 2.0, BorderAlignment::Outside))
            .radius(10.0, 20.0, 30.0, 40.0)
            .shadow(Color::rgba(0.0, 0.0, 0.0, 0.8), 5.0, 5.0, 15.0)
            .padding(8.0, 12.0, 16.0, 20.0)
            .width(250.0)
            .height(150.0);

        assert_eq!(
            c.style.bg,
            Some(zenthra_core::Background::Solid(Color::RED))
        );
        assert_eq!(
            c.style.border,
            zenthra_core::Border::Solid(Color::BLUE, 2.0)
        );
        assert_eq!(c.style.border_width(), 2.0);
        assert_eq!(c.style.border_color(), Some(Color::BLUE));
        assert_eq!(c.style.border_alignment, BorderAlignment::Outside);
        assert_eq!(c.style.border_alignment_f32(), 1.0);
        assert_eq!(c.style.radius, [10.0, 20.0, 30.0, 40.0]);
        // GPU RectInstance expects [bl, br, tr, tl] = [40.0, 30.0, 20.0, 10.0]
        assert_eq!(c.style.gpu_radius(), [40.0, 30.0, 20.0, 10.0]);
        assert_eq!(c.style.shadow_color, Some(Color::rgba(0.0, 0.0, 0.0, 0.8)));
        assert_eq!(c.style.shadow_offset, [5.0, 5.0]);
        assert_eq!(c.style.shadow_blur, 15.0);
        assert_eq!(c.style.padding.top, 8.0);
        assert_eq!(c.style.padding.right, 12.0);
        assert_eq!(c.style.padding.bottom, 16.0);
        assert_eq!(c.style.padding.left, 20.0);
        assert_eq!(c.style.width, Some(250.0));
        assert_eq!(c.style.height, Some(150.0));

        let (cx, cy, cw, ch) = c.style.inner_bounds(100.0, 100.0, 250.0, 150.0);
        // padding: (t: 8, r: 12, b: 16, l: 20), border_width: 2.0
        assert_eq!(cx, 100.0 + 20.0 + 2.0); // 122.0
        assert_eq!(cy, 100.0 + 8.0 + 2.0); // 110.0
        assert_eq!(cw, 250.0 - 20.0 - 12.0 - 4.0); // 214.0
        assert_eq!(ch, 150.0 - 8.0 - 16.0 - 4.0); // 122.0

        let rect_opt = c.style.build_rect(100.0, 100.0, 250.0, 150.0);
        assert!(rect_opt.is_some());
        let rect = rect_opt.unwrap();
        assert_eq!(rect.pos, [100.0, 100.0]);
        assert_eq!(rect.size, [250.0, 150.0]);
        assert_eq!(rect.border_width, 2.0);

        // 2. Direct style injection via .style(BoxStyle)
        let mut custom_style = BoxStyle::new();
        custom_style.fill_x = true;
        custom_style.fill_y = true;
        custom_style.radius = [5.0, 5.0, 5.0, 5.0];

        let c2 = ui.container().style(custom_style);
        assert!(c2.style.fill_x);
        assert!(c2.style.fill_y);
        assert_eq!(c2.style.gpu_radius(), [5.0, 5.0, 5.0, 5.0]);

        // 3. Container show renders quad with BoxStyle
        ui.container()
            .bg(Color::rgb(0.1, 0.2, 0.3))
            .border((Color::WHITE, 1.5))
            .radius_all(12.0)
            .shadow(Color::rgba(0.0, 0.0, 0.0, 0.25), 0.0, 4.0, 8.0)
            .width(200.0)
            .height(100.0)
            .show(|_| {});

        assert!(!ui.draws.is_empty());
        let rect_draw = ui
            .draws
            .iter()
            .find_map(|d| match d {
                DrawCommand::Rect(r) => Some(&r.instance),
                _ => None,
            })
            .expect("Container background RectInstance should be drawn");

        assert_eq!(rect_draw.size, [200.0, 100.0]);
        assert_eq!(rect_draw.radius, [12.0, 12.0, 12.0, 12.0]);
        assert_eq!(rect_draw.border_width, 1.5);
        assert_eq!(rect_draw.border_color, Color::WHITE.to_array());
        assert_eq!(rect_draw.shadow_offset, [0.0, 4.0]);
        assert_eq!(rect_draw.shadow_blur, 8.0);
        assert_eq!(rect_draw.shadow_color, [0.0, 0.0, 0.0, 0.25]); // Direct alpha from Color::rgba

        // 4. Container with ONLY border (no bg) still renders border cleanly
        ui.draws.clear();
        ui.container()
            .border((Color::RED, 2.0))
            .width(100.0)
            .height(50.0)
            .show(|_| {});

        let border_only_draw = ui
            .draws
            .iter()
            .find_map(|d| match d {
                DrawCommand::Rect(r) => Some(&r.instance),
                _ => None,
            })
            .expect("Container with only border should render a RectInstance");

        assert_eq!(border_only_draw.color, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(border_only_draw.border_width, 2.0);
        assert_eq!(border_only_draw.border_color, Color::RED.to_array());

        // 5. Container hover(Style::border(Border::None)) correctly sets zero border
        let c_hover = ui
            .container()
            .border((Color::WHITE, 2.0))
            .hover(crate::macros::Style::border(zenthra_core::Border::None));

        assert!(c_hover.hover_state.is_some());
        assert_eq!(
            c_hover.hover_state.as_ref().unwrap().style.border,
            zenthra_core::Border::None
        );
    }

    #[test]
    fn overlay_scroll_panel_clips_ghost_touches_above_panel() {
        use zenthra_core::{Id, Rect};
        let mut scroll_state = HashMap::new();
        let mut cursor_state = HashMap::new();
        let mut interaction_state = HashMap::new();
        let mut layout_cache = HashMap::new();
        let mut next_layout_cache = HashMap::new();
        let mut screen_layout_cache = HashMap::new();
        let mut next_screen_layout_cache = HashMap::new();
        let widget_window_map = HashMap::new();
        let mut next_widget_window_map = HashMap::new();
        let image_sizes = HashMap::new();

        // Simulate scrolled-up item: panel starts at y=300..500, scrolled up by 60dp so item 0
        // sits at y=240..280 (completely hidden above panel top y=300). Click at y=260 must NOT hit.
        let mut run_frame = |mouse: (f32, f32),
                             clicked: bool,
                             scroll_state: &mut HashMap<Id, (f32, f32)>,
                             layout_cache: &HashMap<Id, (Rect, u64)>,
                             next_layout_cache: &mut HashMap<Id, (Rect, u64)>,
                             screen_layout_cache: &HashMap<Id, Rect>,
                             next_screen_layout_cache: &mut HashMap<Id, Rect>|
         -> (bool, bool, Id) {
            let mut ui = Ui::new(
                400,
                600,
                1.0,
                None,
                Vec::new(),
                None,
                mouse,
                false,
                scroll_state,
                &mut cursor_state,
                &mut interaction_state,
                None,
                None,
                clicked,
                false,
                0.0,
                layout_cache,
                next_layout_cache,
                screen_layout_cache,
                next_screen_layout_cache,
                &widget_window_map,
                &mut next_widget_window_map,
                &image_sizes,
            );
            let scroll_id = ui.id_from("panel_scroll");
            let mut item0_clicked = false;
            let mut btn0_clicked = false;
            ui.overlay(|ui| {
                ui.container()
                    .id("panel_overlay")
                    .overlay()
                    .pos(0.0, 300.0)
                    .width(400.0)
                    .height(200.0)
                    .clip(true)
                    .column()
                    .show(|ui| {
                        ui.container()
                            .id("panel_scroll")
                            .width(400.0)
                            .height(200.0)
                            .scroll_y(true)
                            .column()
                            .show(|ui| {
                                for idx in 0..8 {
                                    let row_resp = ui
                                        .container()
                                        .id(("row", idx))
                                        .interactive(true)
                                        .width(380.0)
                                        .height(40.0)
                                        .row()
                                        .show(|ui| {
                                            let btn = ui
                                                .button("Tap")
                                                .id(("btn", idx))
                                                .width(80.0)
                                                .height(30.0)
                                                .show();
                                            if idx == 0 && btn.clicked {
                                                btn0_clicked = true;
                                            }
                                        });
                                    if idx == 0 && row_resp.clicked {
                                        item0_clicked = true;
                                    }
                                }
                            });
                    });
            });
            (item0_clicked, btn0_clicked, scroll_id)
        };

        // Frame 1: populate layout caches, then scroll panel_scroll down by 60dp.
        let (_, _, scroll_id) = run_frame(
            (50.0, 260.0),
            false,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        layout_cache = std::mem::take(&mut next_layout_cache);
        screen_layout_cache = std::mem::take(&mut next_screen_layout_cache);
        scroll_state.insert(scroll_id, (0.0, 60.0));

        // Frame 2: apply scroll offset so row 0 / btn 0 sit at y=240..280 (above panel y=300).
        let _ = run_frame(
            (50.0, 260.0),
            false,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        layout_cache = std::mem::take(&mut next_layout_cache);
        screen_layout_cache = std::mem::take(&mut next_screen_layout_cache);

        // Frame 3: tap ABOVE the panel at (50, 260) where scrolled row 0 / btn 0 are clipped out.
        let (row_hit, btn_hit, _) = run_frame(
            (50.0, 260.0),
            true,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        assert!(
            !row_hit,
            "scrolled-off container must not receive ghost clicks above panel"
        );
        assert!(
            !btn_hit,
            "scrolled-off button must not receive ghost clicks above panel"
        );

        // Frame 4: tap INSIDE panel on row 2 (visible at y = 300 + 80 - 60 = 320..360 -> hit at y=335).
        next_layout_cache.clear();
        next_screen_layout_cache.clear();
        let (row0_hit_inside, _, _) = run_frame(
            (50.0, 335.0),
            true,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        assert!(!row0_hit_inside);
    }

    #[test]
    fn nested_overlay_modal_inside_clipped_panel_is_not_cut_off_or_blocked() {
        use zenthra_core::{Id, Rect};
        let mut scroll_state = HashMap::new();
        let mut cursor_state = HashMap::new();
        let mut interaction_state = HashMap::new();
        let mut layout_cache = HashMap::new();
        let mut next_layout_cache = HashMap::new();
        let mut screen_layout_cache = HashMap::new();
        let mut next_screen_layout_cache = HashMap::new();
        let widget_window_map = HashMap::new();
        let mut next_widget_window_map = HashMap::new();
        let image_sizes = HashMap::new();

        let mut run_frame = |mouse: (f32, f32),
                             clicked: bool,
                             scroll_state: &mut HashMap<Id, (f32, f32)>,
                             layout_cache: &HashMap<Id, (Rect, u64)>,
                             next_layout_cache: &mut HashMap<Id, (Rect, u64)>,
                             screen_layout_cache: &HashMap<Id, Rect>,
                             next_screen_layout_cache: &mut HashMap<Id, Rect>|
         -> (bool, Vec<DrawCommand>) {
            let mut ui = Ui::new(
                400,
                900,
                1.0,
                None,
                Vec::new(),
                None,
                mouse,
                false,
                scroll_state,
                &mut cursor_state,
                &mut interaction_state,
                None,
                None,
                clicked,
                false,
                0.0,
                layout_cache,
                next_layout_cache,
                screen_layout_cache,
                next_screen_layout_cache,
                &widget_window_map,
                &mut next_widget_window_map,
                &image_sizes,
            );
            let mut modal_close_clicked = false;
            ui.overlay(|ui| {
                ui.container()
                    .id("panel_overlay")
                    .overlay()
                    .z_index(50.0)
                    .pos(0.0, 620.0)
                    .width(400.0)
                    .height(280.0)
                    .clip(true)
                    .column()
                    .show(|ui| {
                        ui.container()
                            .id("panel_scroll")
                            .width(400.0)
                            .height(280.0)
                            .scroll_y(true)
                            .column()
                            .show(|ui| {
                                let mx = 10.0 - ui.offset_x;
                                let my = 110.0 - ui.offset_y;
                                ui.overlay(|ui| {
                                    ui.container()
                                        .id("floating_modal")
                                        .overlay()
                                        .interactive(true)
                                        .z_index(96.0)
                                        .pos(mx, my)
                                        .width(380.0)
                                        .height(680.0)
                                        .bg(Color::rgb(0.1, 0.1, 0.14))
                                        .column()
                                        .show(|ui| {
                                            let btn = ui
                                                .container()
                                                .id("floating_modal_close")
                                                .interactive(true)
                                                .width(40.0)
                                                .height(30.0)
                                                .show(|_| {});
                                            if btn.clicked {
                                                modal_close_clicked = true;
                                            }
                                        });
                                });
                            });
                    });
            });
            (modal_close_clicked, ui.overlays)
        };

        let (_, overlays) = run_frame(
            (30.0, 125.0),
            false,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        layout_cache = std::mem::take(&mut next_layout_cache);
        screen_layout_cache = std::mem::take(&mut next_screen_layout_cache);

        // Verify floating_modal RectDraw extends above panel y=620 without being clipped to 620.
        let modal_rect = overlays
            .iter()
            .filter_map(|d| match d {
                DrawCommand::Rect(r) if (r.instance.size[0] - 380.0).abs() < 0.5 => {
                    Some(r.instance.clip_rect)
                }
                _ => None,
            })
            .next()
            .expect("floating modal rect should be in overlays");
        assert!(
            modal_rect[1] < 200.0,
            "floating modal clip_rect top ({}) should not be cut to panel top 620",
            modal_rect[1]
        );

        let (clicked, _) = run_frame(
            (30.0, 125.0),
            true,
            &mut scroll_state,
            &layout_cache,
            &mut next_layout_cache,
            &screen_layout_cache,
            &mut next_screen_layout_cache,
        );
        assert!(clicked, "button in floating modal above panel must remain clickable");
    }

    #[test]
    fn horizontal_scroll_row_keeps_stable_position_and_unbounded_max_x() {
        use zenthra_core::{Id, Rect};
        use zenthra_platform::event::PlatformEvent;

        let mut scroll_state = HashMap::new();
        let mut cursor_state = HashMap::new();
        let mut interaction_state = HashMap::new();
        let mut layout_cache = HashMap::new();
        let mut screen_layout_cache = HashMap::new();
        let widget_window_map = HashMap::new();
        let image_sizes = HashMap::new();

        let run_bar_frame = |extra_prefix_containers: usize,
                             events: Vec<PlatformEvent>,
                             mouse: (f32, f32),
                             mouse_down: bool,
                             scroll_state: &mut HashMap<Id, (f32, f32)>,
                             cursor_state: &mut HashMap<Id, usize>,
                             interaction_state: &mut HashMap<Id, f32>,
                             layout_cache: &mut HashMap<Id, (Rect, u64)>,
                             screen_layout_cache: &mut HashMap<Id, Rect>| {
            let mut next_layout_cache = HashMap::new();
            let mut next_screen_layout_cache = HashMap::new();
            let mut next_widget_window_map = HashMap::new();
            let mut trailing_w = 0.0f32;
            let bar_draws = {
                let mut ui = Ui::new(
                    240,
                    200,
                    1.0,
                    None,
                    events,
                    None,
                    mouse,
                    mouse_down,
                    scroll_state,
                    cursor_state,
                    interaction_state,
                    None,
                    None,
                    false,
                    false,
                    0.0,
                    layout_cache,
                    &mut next_layout_cache,
                    screen_layout_cache,
                    &mut next_screen_layout_cache,
                    &widget_window_map,
                    &mut next_widget_window_map,
                    &image_sizes,
                );
                for _ in 0..extra_prefix_containers {
                    ui.container().width(10.0).height(10.0).show(|_| {});
                }
                ui.container()
                    .id("hscroll_bar")
                    .width(240.0)
                    .height(48.0)
                    .scroll_x(true)
                    .row()
                    .gap(6.0)
                    .padding(0.0, 8.0, 0.0, 8.0)
                    .show(|ui| {
                        for idx in 0..6 {
                            let is_last = idx == 5;
                            ui.container()
                                .id(format!("item_{idx}"))
                                .interactive(true)
                                .width(60.0)
                                .height(40.0)
                                .row()
                                .show(|ui| {
                                    if is_last {
                                        ui.container()
                                            .id("trailing_auto")
                                            .width(24.0)
                                            .height(14.0)
                                            .show(|_| {});
                                        trailing_w = ui.max_x - ui.cursor_x + 24.0;
                                    }
                                });
                        }
                    });
                ui.draws
            };
            *layout_cache = next_layout_cache;
            *screen_layout_cache = next_screen_layout_cache;
            (bar_draws, trailing_w)
        };

        // Frame 0: initial layout
        let (_, trailing_w) = run_bar_frame(
            0,
            Vec::new(),
            (100.0, 30.0),
            false,
            &mut scroll_state,
            &mut cursor_state,
            &mut interaction_state,
            &mut layout_cache,
            &mut screen_layout_cache,
        );
        assert!(
            trailing_w >= 24.0,
            "child past bar width must retain valid max_x headroom (got {trailing_w})"
        );
        let item0_id = Id::from_u64({
            let mut h = std::collections::hash_map::DefaultHasher::new();
            use std::hash::{Hash, Hasher};
            "item_0".hash(&mut h);
            h.finish()
        });
        let base_x = screen_layout_cache[&item0_id].origin.x;

        // Frame 1: touch scroll left by 50dp
        let (draws_scrolled, _) = run_bar_frame(
            12,
            vec![PlatformEvent::TouchScroll {
                delta_x: -50.0,
                delta_y: 0.0,
            }],
            (100.0, 30.0),
            true,
            &mut scroll_state,
            &mut cursor_state,
            &mut interaction_state,
            &mut layout_cache,
            &mut screen_layout_cache,
        );
        let scrolled_x = screen_layout_cache[&item0_id].origin.x;
        assert!(
            (scrolled_x - (base_x - 50.0)).abs() < 0.01,
            "TouchScroll should shift item_0 by -50.0 (base={base_x}, got={scrolled_x})"
        );
        assert!(draws_scrolled.len() >= 1);

        // Frame 2: idle frame with different prefix id_counter count must NOT jump back
        run_bar_frame(
            1,
            Vec::new(),
            (100.0, 30.0),
            true,
            &mut scroll_state,
            &mut cursor_state,
            &mut interaction_state,
            &mut layout_cache,
            &mut screen_layout_cache,
        );
        let steady_x = screen_layout_cache[&item0_id].origin.x;
        assert!(
            (steady_x - scrolled_x).abs() < 0.01,
            "item_0 must stay at {scrolled_x} across frames, got {steady_x}"
        );
    }
}
