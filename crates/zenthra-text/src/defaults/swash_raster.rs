use crate::traits::rasterizer::Rasterizer;
use crate::types::glyph::RasterizedGlyph;
use crate::types::shaped_glyph::ShapedGlyph;
use cosmic_text::{FontSystem, SwashCache};

/// A Rasterizer implementation that uses the `swash` engine.
///
/// This default implementation leverages `cosmic-text`'s SwashCache,
/// but wraps it to satisfy the Zentype Rasterizer trait.
use std::sync::{Arc, Mutex};

/// A Rasterizer implementation that uses the `swash` engine.
///
/// This default implementation leverages `cosmic-text`'s SwashCache,
/// but wraps it to satisfy the Zentype Rasterizer trait.
pub struct SwashRasterizer {
    cache: SwashCache,
    font_system: Arc<Mutex<FontSystem>>,
}

impl SwashRasterizer {
    /// Creates a new SwashRasterizer with a shared FontSystem.
    pub fn new(font_system: Arc<Mutex<FontSystem>>) -> Self {
        Self {
            cache: SwashCache::new(),
            font_system,
        }
    }

    /// Access the internal font system (to synchronize fonts).
    pub fn font_system(&self) -> Arc<Mutex<FontSystem>> {
        self.font_system.clone()
    }
}

impl Rasterizer for SwashRasterizer {
    fn rasterize(&mut self, glyph: &ShapedGlyph) -> Option<RasterizedGlyph> {
        let mut fs = self.font_system.lock().unwrap();
        // Rasterize uncached since GlyphAtlas already caches uploaded glyphs in GPU memory;
        // retaining every SwashImage in CPU memory would grow unboundedly across long sessions.
        if let Some(image) = self.cache.get_image_uncached(&mut fs, glyph.key) {
            if image.placement.width > 0 && image.placement.height > 0 {
                let is_color = matches!(image.content, cosmic_text::SwashContent::Color);
                return Some(RasterizedGlyph {
                    width: image.placement.width,
                    height: image.placement.height,
                    left: image.placement.left,
                    top: image.placement.top,
                    data: image.data,
                    is_color,
                });
            }
        }

        // Fallback for COLRv1 / COLRv0 glyphs (e.g., Android NotoColorEmoji.ttf) where swash returns empty.
        let colr = super::colr_raster::rasterize_colr_glyph(&mut fs, glyph.key)?;
        Some(RasterizedGlyph {
            width: colr.width,
            height: colr.height,
            left: colr.left,
            top: colr.top,
            data: colr.rgba,
            is_color: true,
        })
    }
}
