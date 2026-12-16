use crate::defaults::cosmic_font::CosmicFontProvider;
use crate::defaults::swash_raster::SwashRasterizer;
use crate::renderer::TextRenderer;
use crate::traits::FontProvider;
use std::sync::{Arc, Mutex};

use crate::primitives::shaped_buffer::ShapedBuffer;
use crate::types::color::Color;
use crate::types::options::TextOptions;

/// The "Zero-Config" entry point for the Zentype engine.
///
/// This managed API handles the entire lifecycle of font shaping,
/// rasterization, and GPU atlas management internally.
pub struct Zentype {
    renderer: TextRenderer,
}

impl Zentype {
    /// Creates a new Zentype instance with all default engines enabled.
    pub fn new(
        device: std::sync::Arc<wgpu::Device>,
        queue: &wgpu::Queue,
        config: &wgpu::SurfaceConfiguration,
    ) -> Self {
        // Initialize default engines
        let shaper = Box::new(CosmicFontProvider::new());

        // Auto-discover and load all fonts from assets/fonts/
        let font_system = shaper.font_system();
        let fonts_dir = std::path::Path::new("assets/fonts");
        if fonts_dir.is_dir() {
            if let Ok(entries) = std::fs::read_dir(fonts_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let is_font = path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| {
                            ext.eq_ignore_ascii_case("ttf") || ext.eq_ignore_ascii_case("otf")
                        })
                        .unwrap_or(false);

                    if is_font {
                        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
                        let fs_clone = font_system.clone();
                        let p = path.clone();
                        if size > 500_000 {
                            // Large font (e.g. SymbolsNerdFont 2.5MB): load in background thread
                            std::thread::spawn(move || {
                                if let Ok(mut fs) = fs_clone.lock() {
                                    let _ = fs.db_mut().load_font_file(&p);
                                }
                            });
                        } else {
                            // Small font (e.g. Moderniz 11KB): load synchronously for instant availability
                            if let Ok(mut fs) = font_system.lock() {
                                let _ = fs.db_mut().load_font_file(&path);
                            }
                        }
                    }
                }
            }
        }

        // Embedded fallback for Moderniz font to guarantee branding availability anywhere
        if let Ok(mut fs) = font_system.lock() {
            let _ = fs
                .db_mut()
                .load_font_data(include_bytes!("../../assets/fonts/Moderniz.otf").to_vec());
        }

        let font_system = shaper.font_system();
        let rasterizer = Box::new(SwashRasterizer::new(font_system));
        let atlas = crate::primitives::atlas::GlyphAtlas::new(&device, 2048);

        // Build the managed renderer
        let renderer = TextRenderer::new(device, queue, config, shaper, rasterizer, atlas);

        Self { renderer }
    }

    /// Prepares text for drawing in the current frame at the specified position.
    /// Returns the ShapedBuffer for interactivity.
    pub fn queue_text(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        pos: [f32; 2],
        options: &TextOptions,
    ) {
        self.renderer.queue_text(queue, text, pos, options);
    }

    pub fn draw(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        pos: [f32; 2],
        options: &TextOptions,
    ) -> ShapedBuffer {
        self.renderer.draw(queue, text, pos, options)
    }

    /// A convenience method for printing simple text labels.
    pub fn print(
        &mut self,
        queue: &wgpu::Queue,
        text: &str,
        pos: [f32; 2],
        size: f32,
        color: Color,
    ) -> ShapedBuffer {
        let options = TextOptions::new().size(size).color(color);

        self.renderer.draw(queue, text, pos, &options)
    }

    /// Draws a solid colored rectangle with optional clipping.
    /// Perfect for cursors, underlines, or selection highlights.
    pub fn draw_rect(&mut self, pos: [f32; 2], size: [f32; 2], color: Color, clip_rect: [f32; 4]) {
        self.renderer.draw_rect(pos, size, color, clip_rect);
    }

    /// Finds the character index at the given screen-space coordinates for a specific buffer.
    pub fn hit_test(
        &self,
        buffer: &ShapedBuffer,
        pos: [f32; 2],
        options: &TextOptions,
        mouse_pos: [f32; 2],
    ) -> usize {
        self.renderer.hit_test(buffer, pos, options, mouse_pos)
    }

    /// Returns the screen-space position for a given character index in a specific buffer.
    pub fn position_at(
        &self,
        buffer: &ShapedBuffer,
        pos: [f32; 2],
        options: &TextOptions,
        index: usize,
    ) -> Option<[f32; 2]> {
        self.renderer.position_at(buffer, pos, options, index)
    }

    /// Resizes the engine's projection to match the window dimensions.
    pub fn resize(&mut self, queue: &wgpu::Queue, width: u32, height: u32) {
        self.renderer.resize(queue, width, height);
    }

    /// Resets per-frame pooled GPU buffers and resets the glyph atlas if needed.
    pub fn begin_frame(&mut self) {
        self.renderer.begin_frame();
    }

    /// Uploads queued text instances into a pooled GPU vertex buffer slot for deferred pass drawing.
    pub fn prepare_slot_with_queue(&mut self, queue: &wgpu::Queue) -> Option<(usize, u32)> {
        self.renderer.prepare_slot_with_queue(queue)
    }

    /// Draws a previously prepared text buffer slot inside an active RenderPass.
    pub fn draw_slot<'a>(&'a self, slot_idx: usize, count: u32, rpass: &mut wgpu::RenderPass<'a>) {
        self.renderer.draw_slot(slot_idx, count, rpass);
    }

    /// Renders all accumulated text instances using pooled GPU vertex buffers.
    pub fn render_with_queue<'a>(
        &'a mut self,
        queue: &wgpu::Queue,
        rpass: &mut wgpu::RenderPass<'a>,
    ) {
        self.renderer.render_with_queue(queue, rpass);
    }

    /// Renders all accumulated text instances to the provided RenderPass.
    pub fn render<'a>(&'a mut self, rpass: &mut wgpu::RenderPass<'a>) {
        self.renderer.render(rpass);
    }

    /// Access the underlying renderer for advanced usage.
    pub fn renderer_mut(&mut self) -> &mut TextRenderer {
        &mut self.renderer
    }

    /// Access the font system used by the engine.
    pub fn font_system(&self) -> Arc<Mutex<cosmic_text::FontSystem>> {
        self.renderer.font_system()
    }
}
