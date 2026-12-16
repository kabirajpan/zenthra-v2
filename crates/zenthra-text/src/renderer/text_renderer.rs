use crate::prelude::*;
use crate::primitives::atlas::GlyphAtlas;
use crate::primitives::pipeline::ZentypePipeline;
use crate::traits::font_provider::FontProvider;
use crate::traits::rasterizer::Rasterizer;
use crate::types::VerticalAlignment;
use std::sync::Arc;
use wgpu::util::DeviceExt;
use zenthra_core::Color;

/// A managed renderer for Zentype that handles atlas management,
/// pipeline state, and efficient batching.
pub struct TextRenderer {
    font_provider: Box<dyn FontProvider>,
    rasterizer: Box<dyn Rasterizer>,
    atlas: GlyphAtlas,
    pipeline: ZentypePipeline,

    // GPU Resources
    instance_buffer: Option<wgpu::Buffer>,
    vbuf_pool: Vec<(wgpu::Buffer, u64)>,
    vbuf_cursor: usize,
    instances: Vec<GlyphInstance>,
    device: Arc<wgpu::Device>,

    // Metrics
    screen_size: [f32; 2],
}

impl TextRenderer {
    /// Creates a new TextRenderer with the provided engine implementations.
    pub fn new(
        device: Arc<wgpu::Device>,
        queue: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
        font_provider: Box<dyn FontProvider>,
        rasterizer: Box<dyn Rasterizer>,
        atlas: GlyphAtlas,
    ) -> Self {
        let pipeline = ZentypePipeline::new(&device, &atlas, config);

        let screen_size = [config.width as f32, config.height as f32];
        pipeline.update_screen_size(queue, screen_size[0], screen_size[1]);

        Self {
            font_provider,
            rasterizer,
            atlas,
            pipeline,
            instance_buffer: None,
            vbuf_pool: Vec::new(),
            vbuf_cursor: 0,
            instances: Vec::new(),
            device,
            screen_size,
        }
    }

    /// Resets per-frame pooled GPU buffers and resets the glyph atlas if it filled up.
    pub fn begin_frame(&mut self) {
        self.vbuf_cursor = 0;
        self.atlas.clear_if_needed();
    }

    /// Sets a custom font provider.
    pub fn set_font_provider(&mut self, provider: Box<dyn FontProvider>) {
        self.font_provider = provider;
    }

    /// Sets a custom rasterizer.
    pub fn set_rasterizer(&mut self, rasterizer: Box<dyn Rasterizer>) {
        self.rasterizer = rasterizer;
    }

    /// Appends glyph instances for `text` directly into the batch without returning a cloned `ShapedBuffer`.
    pub fn queue_text(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        pos: [f32; 2],
        options: &TextOptions,
    ) {
        if text.is_empty() || options.color.a <= 0.001 {
            return;
        }
        let buffer = self.prepare_text_arc(queue, text, options);
        let y_offset = self.calculate_valign_offset(&buffer, pos, options);
        let mut render_pos = pos;
        render_pos[1] += y_offset;
        self.pipeline.generate_instances_into(
            &buffer,
            &self.atlas,
            render_pos,
            options,
            &mut self.instances,
        );
    }

    fn prepare_text_arc(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        options: &TextOptions,
    ) -> std::sync::Arc<ShapedBuffer> {
        let layout_width = options.max_width.unwrap_or(20000.0);
        let layout_height = options.max_height.unwrap_or(20000.0);
        self.font_provider
            .set_layout_size(layout_width, layout_height);
        let mut final_options = options.clone();
        final_options.max_width = Some(layout_width);
        let buffer = self.font_provider.shape_arc(text, &final_options);
        for glyph in buffer.glyphs() {
            if self.atlas.get(&glyph.key).is_none() {
                if let Some(rasterized) = self.rasterizer.rasterize(glyph) {
                    self.atlas.insert(queue, glyph.key, &rasterized);
                }
            }
        }
        buffer
    }

    /// Prepares a string for rendering in the current frame at the specified position.
    /// This will shape the text and ensure all required glyphs are in the atlas.
    /// Returns the ShapedBuffer which can be used for hit-testing and interactivity.
    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        pos: [f32; 2],
        options: &TextOptions,
    ) -> ShapedBuffer {
        let layout_width = options.max_width.unwrap_or(20000.0);
        let mut final_options = options.clone();
        final_options.max_width = Some(layout_width);
        let buffer = self.prepare_text_arc(queue, text, &final_options);

        // 4. Calculate vertical alignment offset
        let y_offset = self.calculate_valign_offset(&buffer, pos, &final_options);

        // 5. Generate instances with the provided offset directly into self.instances
        let mut render_pos = pos;
        render_pos[1] += y_offset;

        self.pipeline.generate_instances_into(
            &buffer,
            &self.atlas,
            render_pos,
            &final_options,
            &mut self.instances,
        );

        (*buffer).clone()
    }

    /// Queues a single colored rectangle for rendering with optional clipping.
    /// Useful for cursors, selections, and custom UI elements.
    pub fn draw_rect(&mut self, pos: [f32; 2], size: [f32; 2], color: Color, clip_rect: [f32; 4]) {
        self.instances.push(GlyphInstance {
            pos,
            size,
            uv_pos: [0.0, 0.0],
            uv_size: [0.0, 0.0],
            color: [0.0, 0.0, 0.0, 0.0],
            bg_color: color.to_array(),
            clip_rect,
        });
    }

    fn calculate_valign_offset(
        &self,
        buffer: &ShapedBuffer,
        pos: [f32; 2],
        options: &TextOptions,
    ) -> f32 {
        if let Some(valign) = options.valign {
            let (_, content_height) = buffer.content_size();
            let max_h = options.max_height.unwrap_or(self.screen_size[1] - pos[1]);
            let available_height = max_h;

            match valign {
                VerticalAlignment::Top => 0.0,
                VerticalAlignment::Center => (available_height - content_height) / 2.0,
                VerticalAlignment::Bottom => available_height - content_height,
            }
        } else {
            0.0
        }
    }

    fn calculate_visual_shift(&self, buffer: &ShapedBuffer, options: &TextOptions) -> f32 {
        let font_size = options.font_size;
        let actual_lh = if options.line_height > 3.0 {
            options.line_height
        } else {
            (font_size * options.line_height).max(font_size)
        };
        let half_leading = (actual_lh - font_size).max(0.0) / 2.0;
        let visual_ascent = font_size * 0.85 + half_leading;
        let first_line_y = buffer.lines().first().map(|l| l.y).unwrap_or(visual_ascent);
        visual_ascent - first_line_y
    }

    /// Finds the character index at the given screen-space coordinates.
    /// This handles the translation from screen space to text-local space,
    /// accounting for position and padding.
    pub fn hit_test(
        &self,
        buffer: &ShapedBuffer,
        pos: [f32; 2],
        options: &TextOptions,
        mouse_pos: [f32; 2],
    ) -> usize {
        let y_offset = self.calculate_valign_offset(buffer, pos, options);
        let v_shift = self.calculate_visual_shift(buffer, options);

        let x = mouse_pos[0] - pos[0];
        let y = mouse_pos[1] - pos[1] - y_offset - v_shift;

        buffer.index_at(x, y)
    }

    /// Returns the screen-space position for a given character index.
    pub fn position_at(
        &self,
        buffer: &ShapedBuffer,
        pos: [f32; 2],
        options: &TextOptions,
        index: usize,
    ) -> Option<[f32; 2]> {
        let y_offset = self.calculate_valign_offset(buffer, pos, options);
        let v_shift = self.calculate_visual_shift(buffer, options);

        buffer
            .position_at(index)
            .map(|(lx, ly)| [lx + pos[0], ly + pos[1] + y_offset + v_shift])
    }

    /// Uploads the accumulated text instances to a pooled vertex buffer slot and clears `self.instances`.
    /// Returns `(slot_idx, instance_count)` for drawing via `draw_slot` inside an active `RenderPass`.
    pub fn prepare_slot_with_queue(&mut self, queue: &wgpu::Queue) -> Option<(usize, u32)> {
        if self.instances.is_empty() {
            return None;
        }

        let bytes: &[u8] = bytemuck::cast_slice(&self.instances);
        let byte_len = bytes.len() as wgpu::BufferAddress;
        let needed = byte_len.max(256);

        let slot_idx = self.vbuf_cursor;
        self.vbuf_cursor += 1;
        if slot_idx >= self.vbuf_pool.len() {
            let cap = needed.next_power_of_two();
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Zentype Instance Pooled"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vbuf_pool.push((buf, cap));
        } else if self.vbuf_pool[slot_idx].1 < needed {
            let cap = needed.next_power_of_two();
            let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Zentype Instance Pooled"),
                size: cap,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.vbuf_pool[slot_idx] = (buf, cap);
        }

        let (ref buf, _) = self.vbuf_pool[slot_idx];
        queue.write_buffer(buf, 0, bytes);
        let count = self.instances.len() as u32;
        self.instances.clear();
        Some((slot_idx, count))
    }

    /// Draws a previously prepared text buffer slot into the provided RenderPass.
    pub fn draw_slot<'a>(&'a self, slot_idx: usize, count: u32, rpass: &mut wgpu::RenderPass<'a>) {
        if count == 0 {
            return;
        }
        let Some((ref buf, _)) = self.vbuf_pool.get(slot_idx) else {
            return;
        };
        let byte_len = (count as u64) * (std::mem::size_of::<GlyphInstance>() as u64);
        rpass.set_pipeline(self.pipeline.pipeline());
        rpass.set_bind_group(0, self.pipeline.atlas_bind_group(), &[]);
        rpass.set_bind_group(1, self.pipeline.uniform_bind_group(), &[]);
        rpass.set_vertex_buffer(0, buf.slice(0..byte_len));
        rpass.draw(0..4, 0..count);
    }

    /// Submits the accumulated text instances to the provided RenderPass using pooled GPU buffers.
    pub fn render_with_queue<'a>(
        &'a mut self,
        queue: &wgpu::Queue,
        rpass: &mut wgpu::RenderPass<'a>,
    ) {
        if let Some((slot_idx, count)) = self.prepare_slot_with_queue(queue) {
            self.draw_slot(slot_idx, count, rpass);
        }
    }

    /// Submits the accumulated text instances to the provided RenderPass.
    pub fn render<'a>(&'a mut self, rpass: &mut wgpu::RenderPass<'a>) {
        if self.instances.is_empty() {
            return;
        }

        let required_size =
            (self.instances.len() * std::mem::size_of::<GlyphInstance>()) as wgpu::BufferAddress;

        self.instance_buffer = Some(self.device.create_buffer_init(
            &wgpu::util::BufferInitDescriptor {
                label: Some("Zentype Instance Buffer"),
                contents: bytemuck::cast_slice(&self.instances),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            },
        ));

        if let Some(buf) = &self.instance_buffer {
            rpass.set_pipeline(self.pipeline.pipeline());
            rpass.set_bind_group(0, self.pipeline.atlas_bind_group(), &[]);
            rpass.set_bind_group(1, self.pipeline.uniform_bind_group(), &[]);
            rpass.set_vertex_buffer(0, buf.slice(0..required_size));
            rpass.draw(0..4, 0..self.instances.len() as u32);
        }

        self.instances.clear();
    }

    /// Updates the projection matrix to match the new surface size.
    pub fn resize(&mut self, queue: &wgpu::Queue, width: u32, height: u32) {
        self.screen_size = [width as f32, height as f32];
        self.pipeline
            .update_screen_size(queue, self.screen_size[0], self.screen_size[1]);
    }

    /// Access the underlying font system.
    pub fn font_system(&self) -> std::sync::Arc<std::sync::Mutex<cosmic_text::FontSystem>> {
        self.font_provider.font_system()
    }
}
