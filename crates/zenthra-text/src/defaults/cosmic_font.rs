use crate::primitives::shaped_buffer::ShapedBuffer;
use crate::traits::{FontMetrics, FontProvider};
use crate::types::options::TextOptions;
use crate::types::shaped_glyph::ShapedGlyph;
use cosmic_text::{Buffer, FontSystem, Metrics, Shaping};
use std::path::Path;
use std::sync::{Arc, Mutex};

struct ZenthraFallback;

impl cosmic_text::Fallback for ZenthraFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &[
            "Roboto",
            "Noto Sans",
            "Moderniz",
            "Symbols Nerd Font",
            "Noto Color Emoji",
            "Apple Color Emoji",
            "Segoe UI Emoji",
            "DejaVu Sans",
            "Liberation Sans",
            "Arial",
            "sans-serif",
        ]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &[]
    }

    fn script_fallback(&self, _script: unicode_script::Script, _locale: &str) -> &[&'static str] {
        &[]
    }
}

pub struct CosmicFontProvider {
    pub font_system: Arc<Mutex<FontSystem>>,
    pub buffer: Buffer,
}

impl CosmicFontProvider {
    pub fn new() -> Self {
        let temp = FontSystem::new();
        let (locale, mut db) = temp.into_locale_and_db();

        #[cfg(target_os = "android")]
        {
            let _ = db.load_font_file("/system/fonts/Roboto-Regular.ttf");
            let _ = db.load_font_file("/system/fonts/NotoColorEmoji.ttf");
            let _ = db.load_font_file("/system/fonts/NotoColorEmojiCompat.ttf");
            let _ = db.load_fonts_dir("/system/fonts");
            let _ = db.load_fonts_dir("/product/fonts");
        }
        let _ = db.load_font_data(include_bytes!("../../assets/fonts/Moderniz.otf").to_vec());

        let font_system = Arc::new(Mutex::new(FontSystem::new_with_locale_and_db_and_fallback(
            locale,
            db,
            ZenthraFallback,
        )));
        let buffer = Buffer::new(&mut font_system.lock().unwrap(), Metrics::new(16.0, 20.0));
        Self {
            font_system,
            buffer,
        }
    }

    pub fn new_with_system(font_system: Arc<Mutex<FontSystem>>) -> Self {
        let buffer = Buffer::new(&mut font_system.lock().unwrap(), Metrics::new(16.0, 20.0));
        Self {
            font_system,
            buffer,
        }
    }

    pub fn set_layout_size(&mut self, width: f32, height: f32) {
        self.buffer.set_size(Some(width), Some(height));
    }

    pub fn shape(&mut self, text: &str, options: &TextOptions) -> ShapedBuffer {
        let mut fs = self.font_system.lock().unwrap();

        // Apply metrics and wrap mode from options
        let font_size = options.font_size;
        let line_height = if options.line_height > 3.0 {
            options.line_height
        } else {
            font_size * options.line_height
        };
        self.buffer
            .set_metrics(Metrics::new(font_size, line_height));

        let wrap = match options.wrap {
            crate::types::options::TextWrap::Word => cosmic_text::Wrap::WordOrGlyph,
            crate::types::options::TextWrap::Character => cosmic_text::Wrap::Glyph,
            crate::types::options::TextWrap::None => cosmic_text::Wrap::None,
        };
        self.buffer.set_wrap(wrap);

        // If max_width is specified in options, override current buffer width
        if let Some(mw) = options.max_width {
            let current_h = self.buffer.size().1.unwrap_or(10000.0);
            self.buffer.set_size(Some(mw), Some(current_h));
        }

        let mut final_text = text.to_string();
        if options.ellipsis
            && options.max_width.is_some()
            && options.wrap == crate::types::options::TextWrap::None
        {
            let max_w = options.max_width.unwrap();
            self.buffer
                .set_text(text, &options.as_attrs(), Shaping::Advanced, None);
            self.buffer.shape_until_scroll(&mut fs, false);
            let mut original_w = 0.0f32;
            for run in self.buffer.layout_runs() {
                for glyph in run.glyphs.iter() {
                    original_w = original_w.max(glyph.x + glyph.w);
                }
            }
            if original_w > max_w {
                let chars: Vec<char> = text.chars().collect();
                let mut low = 0;
                let mut high = chars.len();
                let mut best_fit = String::new();
                while low <= high {
                    let mid = (low + high) / 2;
                    let test_str = format!("{}...", &chars[0..mid].iter().collect::<String>());
                    self.buffer
                        .set_text(&test_str, &options.as_attrs(), Shaping::Advanced, None);
                    self.buffer.shape_until_scroll(&mut fs, false);
                    let mut test_w = 0.0f32;
                    for run in self.buffer.layout_runs() {
                        for glyph in run.glyphs.iter() {
                            test_w = test_w.max(glyph.x + glyph.w);
                        }
                    }
                    if test_w <= max_w {
                        best_fit = test_str;
                        low = mid + 1;
                    } else {
                        if mid == 0 {
                            break;
                        }
                        high = mid - 1;
                    }
                }
                final_text = if best_fit.is_empty() {
                    "...".to_string()
                } else {
                    best_fit
                };
            }
        }

        self.buffer
            .set_text(&final_text, &options.as_attrs(), Shaping::Advanced, None);

        // Apply alignment before final layout
        if let Some(alignment) = options.align {
            let align = match alignment {
                crate::types::options::HorizontalAlignment::Left => cosmic_text::Align::Left,
                crate::types::options::HorizontalAlignment::Center => cosmic_text::Align::Center,
                crate::types::options::HorizontalAlignment::Right => cosmic_text::Align::Right,
                crate::types::options::HorizontalAlignment::Justified => {
                    cosmic_text::Align::Justified
                }
            };
            for line in self.buffer.lines.iter_mut() {
                line.set_align(Some(align));
            }
        }

        self.buffer.shape_until_scroll(&mut fs, false);

        let metrics = self.buffer.metrics();

        // Use the natural baseline of the first run as our anchor.
        // This keeps single-line Inputs "perfect".
        let mut anchor_y = metrics.font_size as f32;
        if let Some(first_run) = self.buffer.layout_runs().next() {
            anchor_y = first_run.line_y - (first_run.line_i as f32 * metrics.line_height as f32);
        }

        let mut paragraph_offsets = Vec::new();
        let mut current_offset = 0;
        for line in &self.buffer.lines {
            paragraph_offsets.push(current_offset);
            current_offset += line.text().len() + 1;
        }

        let mut shaped_glyphs = Vec::new();
        let mut lines = Vec::new();
        let mut max_width: f32 = 0.0;
        let mut next_paragraph_i = 0;
        let mut visual_line_i = 0;

        for run in self.buffer.layout_runs() {
            // Fill gaps for empty paragraphs BEFORE the current run's paragraph
            while next_paragraph_i < run.line_i {
                let start_cluster = paragraph_offsets
                    .get(next_paragraph_i)
                    .cloned()
                    .unwrap_or(0);
                let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height as f32);

                lines.push(crate::types::line::LineInfo {
                    x: 0.0,
                    y: grid_y,
                    width: 0.0,
                    start_cluster,
                });
                next_paragraph_i += 1;
                visual_line_i += 1;
            }

            // Real visual line (could be the start of a paragraph or a wrapped segment)
            let paragraph_offset = paragraph_offsets.get(run.line_i).cloned().unwrap_or(0);
            let start_cluster = paragraph_offset + run.glyphs.first().map(|g| g.start).unwrap_or(0);
            let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height as f32);

            lines.push(crate::types::line::LineInfo {
                x: 0.0,
                y: grid_y,
                width: run.line_w,
                start_cluster,
            });

            let sf = if options.scale_factor > 0.0 {
                options.scale_factor
            } else {
                1.0
            };
            for glyph in run.glyphs {
                max_width = max_width.max(glyph.x + glyph.w);
                let physical = glyph.physical((0.0, 0.0), sf);
                shaped_glyphs.push(ShapedGlyph {
                    key: physical.cache_key,
                    cluster: paragraph_offset + glyph.start,
                    x: glyph.x,
                    // Force the glyph to sit on our absolute grid baseline
                    y: grid_y + glyph.y,
                    width: glyph.w,
                    height: 0.0,
                    physical_x: physical.x,
                });
            }

            visual_line_i += 1;
            if next_paragraph_i <= run.line_i {
                next_paragraph_i = run.line_i + 1;
            }
        }

        // Fill trailing gaps (Empty lines at the end)
        while next_paragraph_i < self.buffer.lines.len() {
            let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height as f32);
            let start_cluster = paragraph_offsets
                .get(next_paragraph_i)
                .cloned()
                .unwrap_or(0);
            lines.push(crate::types::line::LineInfo {
                x: 0.0,
                y: grid_y,
                width: 0.0,
                start_cluster,
            });
            next_paragraph_i += 1;
            visual_line_i += 1;
        }

        let max_height = lines.len() as f32 * metrics.line_height as f32;
        ShapedBuffer::new(shaped_glyphs, lines, max_width, max_height)
    }

    pub fn load_font(&mut self, data: Vec<u8>) {
        self.font_system
            .lock()
            .unwrap()
            .db_mut()
            .load_font_data(data);
    }

    pub fn load_font_path(&mut self, path: &Path) -> std::io::Result<()> {
        self.font_system
            .lock()
            .unwrap()
            .db_mut()
            .load_font_file(path)
    }
}

impl FontProvider for CosmicFontProvider {
    fn shape(&mut self, text: &str, options: &TextOptions) -> ShapedBuffer {
        self.shape(text, options)
    }

    fn metrics(&self, options: &TextOptions) -> FontMetrics {
        let font_size = options.font_size;
        let line_height = font_size * options.line_height;

        FontMetrics {
            ascent: font_size,
            descent: -(line_height - font_size),
            line_gap: 0.0,
        }
    }

    fn load_font(&mut self, data: Vec<u8>) {
        self.load_font(data);
    }

    fn load_font_path(&mut self, path: &Path) -> std::io::Result<()> {
        self.load_font_path(path)
    }

    fn set_layout_size(&mut self, width: f32, height: f32) {
        self.set_layout_size(width, height);
    }

    fn font_system(&self) -> Arc<Mutex<FontSystem>> {
        self.font_system.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::options::{TextOptions, TextWrap};

    #[test]
    fn test_shape_long_error_wrapping() {
        let font_system = Arc::new(Mutex::new(FontSystem::new()));
        let mut provider = CosmicFontProvider::new_with_system(font_system);
        let error_text = r#"Agent error: Gemini api error: 429 Too Many Requests: { "error": { "code": 429, "message": "Resource has been exhausted (e.g. check quota).", "status": "RESOURCE_EXHAUSTED", "details": [ { "@type": "type.googleapis.com/google.rpc.QuotaFailure", "violations": [ { "subject": "project:12345", "description": "GenerateRequestsPerMinutePerProjectPerModel-FreeTier" } ] } ] } }"#;

        let mut opts = TextOptions::default();
        opts.font_size = 11.0;
        opts.line_height = 1.65;
        opts.max_width = Some(300.0);
        opts.wrap = TextWrap::Word;
        provider.set_layout_size(300.0, 700.0);
        let buffer = provider.shape(error_text, &opts);
        assert!(buffer.lines().len() > 1);
    }

    #[test]
    fn test_ellipsis_truncation() {
        let font_system = Arc::new(Mutex::new(FontSystem::new()));
        let mut provider = CosmicFontProvider::new_with_system(font_system);
        let text = "This very long single line of text will be neatly truncated with an ellipsis rather than overflowing its parent container boundary.";

        let mut opts = TextOptions::default();
        opts.font_size = 14.0;
        opts.line_height = 1.4;
        opts.max_width = Some(250.0);
        opts.wrap = TextWrap::None;
        opts.ellipsis = true;

        provider.set_layout_size(250.0, 100.0);
        let buffer = provider.shape(text, &opts);
        assert_eq!(buffer.lines().len(), 1);
        assert!(buffer.size().0 <= 250.0);
        assert!(buffer.glyphs().len() > 10);
    }
}
