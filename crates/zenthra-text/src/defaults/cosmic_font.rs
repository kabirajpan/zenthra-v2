use crate::primitives::shaped_buffer::ShapedBuffer;
use crate::traits::{FontMetrics, FontProvider};
use crate::types::options::{FontStyle, FontWeight, HorizontalAlignment, TextOptions, TextWrap};
use crate::types::shaped_glyph::ShapedGlyph;
use cosmic_text::{Buffer, FontSystem, Metrics, Shaping};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

static FONT_DB_EPOCH: AtomicU64 = AtomicU64::new(1);
static FONTS_UPDATED_WAKER: std::sync::OnceLock<
    Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
> = std::sync::OnceLock::new();

/// Registers an optional callback invoked when background system font loading completes.
pub fn register_fonts_updated_waker(waker: Arc<dyn Fn() + Send + Sync>) {
    let mtx = FONTS_UPDATED_WAKER.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = mtx.lock() {
        *g = Some(waker);
    }
}

/// Marks cached text shaping results as stale after external font database updates.
pub fn invalidate_shape_cache() {
    FONT_DB_EPOCH.fetch_add(1, Ordering::Relaxed);
    if let Some(mtx) = FONTS_UPDATED_WAKER.get() {
        if let Ok(g) = mtx.lock() {
            if let Some(waker) = g.as_ref() {
                waker();
            }
        }
    }
}

#[derive(Clone)]
struct ShapeKeyOwned {
    font_system_ptr: usize,
    font_epoch: u64,
    text: Box<str>,
    font_size_bits: u32,
    line_height_bits: u32,
    letter_spacing_bits: u32,
    wrap: u8,
    ellipsis: bool,
    align: Option<u8>,
    max_width_bits: Option<u32>,
    max_height_bits: Option<u32>,
    scale_factor_bits: u32,
    font_family: Option<Box<str>>,
    font_weight: u16,
    font_style: u8,
}

impl ShapeKeyOwned {
    #[inline]
    fn matches(
        &self,
        font_system_ptr: usize,
        font_epoch: u64,
        text: &str,
        font_size_bits: u32,
        line_height_bits: u32,
        letter_spacing_bits: u32,
        wrap: u8,
        ellipsis: bool,
        align: Option<u8>,
        max_width_bits: Option<u32>,
        max_height_bits: Option<u32>,
        scale_factor_bits: u32,
        font_family: Option<&str>,
        font_weight: u16,
        font_style: u8,
    ) -> bool {
        self.font_system_ptr == font_system_ptr
            && self.font_epoch == font_epoch
            && self.font_size_bits == font_size_bits
            && self.line_height_bits == line_height_bits
            && self.letter_spacing_bits == letter_spacing_bits
            && self.wrap == wrap
            && self.ellipsis == ellipsis
            && self.align == align
            && self.max_width_bits == max_width_bits
            && self.max_height_bits == max_height_bits
            && self.scale_factor_bits == scale_factor_bits
            && self.font_weight == font_weight
            && self.font_style == font_style
            && self.font_family.as_deref() == font_family
            && &*self.text == text
    }
}

struct ShapeCacheEntry {
    last_used: u64,
    key: ShapeKeyOwned,
    buffer: Arc<ShapedBuffer>,
}

struct ThreadShapeCache {
    buckets: HashMap<u64, Vec<ShapeCacheEntry>>,
    scratch_buffer: Option<(usize, Buffer)>,
    tick: u64,
    entry_count: usize,
}

impl ThreadShapeCache {
    fn new() -> Self {
        Self {
            buckets: HashMap::with_capacity(512),
            scratch_buffer: None,
            tick: 0,
            entry_count: 0,
        }
    }
}

thread_local! {
    static SHAPE_CACHE: RefCell<ThreadShapeCache> = RefCell::new(ThreadShapeCache::new());
}

fn weight_to_u16(w: FontWeight) -> u16 {
    match w {
        FontWeight::Thin => 100,
        FontWeight::ExtraLight => 200,
        FontWeight::Light => 300,
        FontWeight::Regular => 400,
        FontWeight::Medium => 500,
        FontWeight::SemiBold => 600,
        FontWeight::Bold => 700,
        FontWeight::ExtraBold => 800,
        FontWeight::Black => 900,
        FontWeight::Custom(v) => v,
    }
}

#[inline]
fn fnv_u64(h: &mut u64, v: u64) {
    *h ^= v;
    *h = h.wrapping_mul(0x100000001b3);
}

#[allow(clippy::too_many_arguments)]
fn hash_shape_params(
    font_system_ptr: usize,
    font_epoch: u64,
    text: &str,
    options: &TextOptions,
    layout_width: Option<f32>,
    layout_height: Option<f32>,
) -> (u64, u8, Option<u8>, u8, Option<u32>, Option<u32>, u16) {
    let wrap = match options.wrap {
        TextWrap::Word => 0,
        TextWrap::Character => 1,
        TextWrap::None => 2,
    };
    let align = options.align.map(|a| match a {
        HorizontalAlignment::Left => 0,
        HorizontalAlignment::Center => 1,
        HorizontalAlignment::Right => 2,
        HorizontalAlignment::Justified => 3,
    });
    let font_style = match options.font_style {
        FontStyle::Normal => 0,
        FontStyle::Italic => 1,
        FontStyle::Oblique => 2,
    };
    let mw = options.max_width.or(layout_width).map(f32::to_bits);
    let mh = options.max_height.or(layout_height).map(f32::to_bits);
    let fw = weight_to_u16(options.font_weight);

    let mut h: u64 = 0xcbf29ce484222325;
    fnv_u64(&mut h, font_system_ptr as u64);
    fnv_u64(&mut h, font_epoch);
    fnv_u64(&mut h, options.font_size.to_bits() as u64);
    fnv_u64(&mut h, options.line_height.to_bits() as u64);
    fnv_u64(&mut h, options.letter_spacing.to_bits() as u64);
    fnv_u64(&mut h, wrap as u64);
    fnv_u64(&mut h, options.ellipsis as u64);
    fnv_u64(&mut h, align.map(|v| v as u64 + 1).unwrap_or(0));
    fnv_u64(&mut h, mw.map(|v| v as u64 + 1).unwrap_or(0));
    fnv_u64(&mut h, mh.map(|v| v as u64 + 1).unwrap_or(0));
    fnv_u64(&mut h, options.scale_factor.to_bits() as u64);
    fnv_u64(&mut h, fw as u64);
    fnv_u64(&mut h, font_style as u64);
    if let Some(ref fam) = options.font_family {
        fnv_u64(&mut h, fam.len() as u64 + 1);
        for b in fam.as_bytes() {
            fnv_u64(&mut h, *b as u64);
        }
    } else {
        fnv_u64(&mut h, 0);
    }
    fnv_u64(&mut h, text.len() as u64);
    for b in text.as_bytes() {
        fnv_u64(&mut h, *b as u64);
    }
    (h, wrap, align, font_style, mw, mh, fw)
}

struct ZenthraFallback;

impl cosmic_text::Fallback for ZenthraFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &[
            "Roboto",
            "Noto Sans",
            "Moderniz",
            "Noto Color Emoji",
            "Apple Color Emoji",
            "Segoe UI Emoji",
            "Symbols Nerd Font",
            "DejaVu Sans",
            "Liberation Sans",
            "Arial",
            "sans-serif",
        ]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &[]
    }

    fn script_fallback(&self, script: unicode_script::Script, _locale: &str) -> &[&'static str] {
        use unicode_script::Script;
        match script {
            Script::Arabic | Script::Syriac => &[
                "Noto Naskh Arabic",
                "Noto Sans Arabic",
                "Noto Sans Arabic UI",
                "Geeza Pro",
                "Segoe UI",
                "Tahoma",
                "Arial",
            ],
            Script::Hebrew => &[
                "Noto Sans Hebrew",
                "Arial Hebrew",
                "Segoe UI",
                "Tahoma",
            ],
            Script::Devanagari => &[
                "Noto Sans Devanagari",
                "Noto Sans Devanagari UI",
                "Nirmala UI",
                "Kohinoor Devanagari",
                "FreeSans",
            ],
            Script::Bengali => &[
                "Noto Sans Bengali",
                "Noto Sans Bengali UI",
                "Nirmala UI",
                "Kohinoor Bangla",
            ],
            Script::Tamil => &[
                "Noto Sans Tamil",
                "Noto Sans Tamil UI",
                "Nirmala UI",
                "Tamil Sangam MN",
            ],
            Script::Telugu => &[
                "Noto Sans Telugu",
                "Noto Sans Telugu UI",
                "Nirmala UI",
                "Kohinoor Telugu",
            ],
            Script::Gujarati => &["Noto Sans Gujarati", "Nirmala UI", "Gujarati Sangam MN"],
            Script::Gurmukhi => &["Noto Sans Gurmukhi", "Nirmala UI", "Gurmukhi MN"],
            Script::Kannada => &["Noto Sans Kannada", "Nirmala UI", "Kannada Sangam MN"],
            Script::Malayalam => &["Noto Sans Malayalam", "Nirmala UI", "Malayalam Sangam MN"],
            Script::Oriya => &["Noto Sans Oriya", "Nirmala UI", "Oriya Sangam MN"],
            Script::Thai => &[
                "Noto Sans Thai",
                "Noto Sans Thai UI",
                "Leelawadee UI",
                "Thonburi",
                "Garuda",
            ],
            Script::Lao => &["Noto Sans Lao", "Leelawadee UI", "Lao MN"],
            Script::Khmer => &["Noto Sans Khmer", "Khmer OS", "Khmer Sangam MN", "Leelawadee UI"],
            Script::Myanmar => &["Noto Sans Myanmar", "Myanmar MN", "Myanmar Text"],
            Script::Tibetan => &["Noto Serif Tibetan", "Microsoft Himalaya", "Kailasa"],
            Script::Ethiopic => &["Noto Sans Ethiopic", "Nyala", "Kefa"],
            Script::Georgian => &["Noto Sans Georgian", "Sylfaen"],
            Script::Armenian => &["Noto Sans Armenian", "Mshtakan", "Sylfaen"],
            Script::Greek => &["Roboto", "Noto Sans", "Segoe UI", "DejaVu Sans"],
            Script::Han | Script::Hiragana | Script::Katakana => &[
                "Noto Sans CJK JP",
                "Noto Sans CJK SC",
                "Noto Sans CJK TC",
                "Yu Gothic",
                "Hiragino Sans",
                "PingFang SC",
                "Microsoft YaHei",
            ],
            Script::Hangul => &[
                "Noto Sans CJK KR",
                "Malgun Gothic",
                "Apple SD Gothic Neo",
            ],
            Script::Cyrillic => &[
                "Roboto",
                "Noto Sans",
                "Segoe UI",
                "DejaVu Sans",
                "Liberation Sans",
            ],
            _ => &[],
        }
    }
}

pub struct CosmicFontProvider {
    pub font_system: Arc<Mutex<FontSystem>>,
    pub buffer: Buffer,
    layout_w: Option<f32>,
    layout_h: Option<f32>,
}

impl CosmicFontProvider {
    pub fn new() -> Self {
        let temp = FontSystem::new();
        let (locale, mut db) = temp.into_locale_and_db();

        #[cfg(target_os = "android")]
        {
            // Fast Frame-0 boot: load only primary UI Latin weights synchronously (<10ms)
            // so `android_main` never stalls or ANRs scanning 300+ system/CJK font files.
            for fast_font in [
                "/system/fonts/Roboto-Regular.ttf",
                "/system/fonts/Roboto-Medium.ttf",
                "/system/fonts/Roboto-Bold.ttf",
                "/system/fonts/RobotoStatic-Regular.ttf",
                "/system/fonts/DroidSans.ttf",
            ] {
                let _ = db.load_font_file(fast_font);
            }
        }
        let _ = db.load_font_data(include_bytes!("../../assets/fonts/Moderniz.otf").to_vec());

        let font_system = Arc::new(Mutex::new(FontSystem::new_with_locale_and_db_and_fallback(
            locale,
            db,
            ZenthraFallback,
        )));

        #[cfg(target_os = "android")]
        {
            let fs_bg = Arc::clone(&font_system);
            let _ = std::thread::Builder::new()
                .name("zenthra-sys-fonts".to_string())
                .spawn(move || {
                    let mut paths = Vec::new();
                    for emoji in [
                        "/system/fonts/NotoColorEmoji.ttf",
                        "/system/fonts/NotoColorEmojiCompat.ttf",
                    ] {
                        let p = std::path::PathBuf::from(emoji);
                        if p.is_file() {
                            paths.push(p);
                        }
                    }
                    for dir in ["/system/fonts", "/product/fonts", "/system_ext/fonts"] {
                        if let Ok(entries) = std::fs::read_dir(dir) {
                            for entry in entries.flatten() {
                                let p = entry.path();
                                let ext_ok = p
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .is_some_and(|e| {
                                        e.eq_ignore_ascii_case("ttf")
                                            || e.eq_ignore_ascii_case("otf")
                                            || e.eq_ignore_ascii_case("ttc")
                                    });
                                if !ext_ok {
                                    continue;
                                }
                                let fname =
                                    p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                                if matches!(
                                    fname,
                                    "Roboto-Regular.ttf"
                                        | "Roboto-Medium.ttf"
                                        | "Roboto-Bold.ttf"
                                        | "RobotoStatic-Regular.ttf"
                                        | "DroidSans.ttf"
                                        | "NotoColorEmoji.ttf"
                                        | "NotoColorEmojiCompat.ttf"
                                ) {
                                    continue;
                                }
                                paths.push(p);
                            }
                        }
                    }
                    // Read & mmap in small batches so UI text shaping locks are never starved.
                    let mut loaded_any = false;
                    for chunk in paths.chunks(16) {
                        if let Ok(mut guard) = fs_bg.lock() {
                            let db_mut = guard.db_mut();
                            for p in chunk {
                                if db_mut.load_font_file(p).is_ok() {
                                    loaded_any = true;
                                }
                            }
                        }
                        std::thread::yield_now();
                    }
                    if loaded_any {
                        invalidate_shape_cache();
                    }
                });
        }

        let buffer = Buffer::new(&mut font_system.lock().unwrap(), Metrics::new(16.0, 20.0));
        Self {
            font_system,
            buffer,
            layout_w: None,
            layout_h: None,
        }
    }

    pub fn new_with_system(font_system: Arc<Mutex<FontSystem>>) -> Self {
        let buffer = Buffer::new(&mut font_system.lock().unwrap(), Metrics::new(16.0, 20.0));
        Self {
            font_system,
            buffer,
            layout_w: None,
            layout_h: None,
        }
    }

    pub fn set_layout_size(&mut self, width: f32, height: f32) {
        self.layout_w = Some(width);
        self.layout_h = Some(height);
    }

    /// Lock-free on cache hit: avoids `Mutex<FontSystem>` locking, lookup `String` allocations,
    /// and `ShapedBuffer` cloning when the shaped text is already cached.
    pub fn shape_cached_arc(
        font_system: &Arc<Mutex<FontSystem>>,
        text: &str,
        options: &TextOptions,
        layout_width: Option<f32>,
        layout_height: Option<f32>,
    ) -> Arc<ShapedBuffer> {
        let ptr = Arc::as_ptr(font_system) as usize;
        let epoch = FONT_DB_EPOCH.load(Ordering::Relaxed);
        let (hash, wrap, align, font_style, mw, mh, fw) =
            hash_shape_params(ptr, epoch, text, options, layout_width, layout_height);
        let fs_bits = options.font_size.to_bits();
        let lh_bits = options.line_height.to_bits();
        let ls_bits = options.letter_spacing.to_bits();
        let sf_bits = options.scale_factor.to_bits();
        let fam_ref = options.font_family.as_deref();

        let hit = SHAPE_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            cache.tick = cache.tick.wrapping_add(1);
            let tick = cache.tick;
            if let Some(bucket) = cache.buckets.get_mut(&hash) {
                for entry in bucket.iter_mut() {
                    if entry.key.matches(
                        ptr,
                        epoch,
                        text,
                        fs_bits,
                        lh_bits,
                        ls_bits,
                        wrap,
                        options.ellipsis,
                        align,
                        mw,
                        mh,
                        sf_bits,
                        fam_ref,
                        fw,
                        font_style,
                    ) {
                        entry.last_used = tick;
                        return Some(Arc::clone(&entry.buffer));
                    }
                }
            }
            None
        });
        if let Some(buf) = hit {
            return buf;
        }

        // Cache miss: acquire FontSystem lock once and shape into reusable scratch buffer.
        let mut fs = font_system.lock().unwrap();
        SHAPE_CACHE.with(|cell| {
            let mut cache = cell.borrow_mut();
            let tick = cache.tick;
            let need_new = cache
                .scratch_buffer
                .as_ref()
                .is_none_or(|(buf_ptr, _)| *buf_ptr != ptr);
            if need_new {
                let buf = Buffer::new(&mut fs, Metrics::new(16.0, 20.0));
                cache.scratch_buffer = Some((ptr, buf));
            }
            let (_, ref mut buf) = cache.scratch_buffer.as_mut().unwrap();
            buf.set_size(layout_width, layout_height);
            let shaped = Arc::new(shape_with_buffer(&mut fs, buf, text, options));

            if cache.entry_count >= 2048 {
                let cutoff = tick.saturating_sub(512);
                let mut new_count = 0usize;
                cache.buckets.retain(|_, bucket| {
                    bucket.retain(|entry| entry.last_used >= cutoff);
                    new_count += bucket.len();
                    !bucket.is_empty()
                });
                cache.entry_count = new_count;
                if cache.entry_count >= 1792 {
                    cache.buckets.clear();
                    cache.entry_count = 0;
                }
            }
            let owned_key = ShapeKeyOwned {
                font_system_ptr: ptr,
                font_epoch: epoch,
                text: text.into(),
                font_size_bits: fs_bits,
                line_height_bits: lh_bits,
                letter_spacing_bits: ls_bits,
                wrap,
                ellipsis: options.ellipsis,
                align,
                max_width_bits: mw,
                max_height_bits: mh,
                scale_factor_bits: sf_bits,
                font_family: fam_ref.map(Into::into),
                font_weight: fw,
                font_style,
            };
            cache
                .buckets
                .entry(hash)
                .or_default()
                .push(ShapeCacheEntry {
                    last_used: tick,
                    key: owned_key,
                    buffer: Arc::clone(&shaped),
                });
            cache.entry_count += 1;
            shaped
        })
    }

    pub fn shape_cached(
        font_system: &Arc<Mutex<FontSystem>>,
        text: &str,
        options: &TextOptions,
        layout_width: Option<f32>,
        layout_height: Option<f32>,
    ) -> ShapedBuffer {
        (*Self::shape_cached_arc(font_system, text, options, layout_width, layout_height)).clone()
    }

    pub fn shape_arc(&mut self, text: &str, options: &TextOptions) -> Arc<ShapedBuffer> {
        Self::shape_cached_arc(&self.font_system, text, options, self.layout_w, self.layout_h)
    }

    pub fn shape(&mut self, text: &str, options: &TextOptions) -> ShapedBuffer {
        (*self.shape_arc(text, options)).clone()
    }

    pub fn load_font(&mut self, data: Vec<u8>) {
        self.font_system
            .lock()
            .unwrap()
            .db_mut()
            .load_font_data(data);
        invalidate_shape_cache();
    }

    pub fn load_font_path(&mut self, path: &Path) -> std::io::Result<()> {
        self.font_system
            .lock()
            .unwrap()
            .db_mut()
            .load_font_file(path)?;
        invalidate_shape_cache();
        Ok(())
    }
}

fn preferred_emoji_family(db: &cosmic_text::fontdb::Database) -> Option<&'static str> {
    for &fam in &["Noto Color Emoji", "Apple Color Emoji", "Segoe UI Emoji"] {
        if db
            .faces()
            .any(|f| f.families.iter().any(|(n, _)| n.eq_ignore_ascii_case(fam)))
        {
            return Some(fam);
        }
    }
    None
}

fn is_base_emoji_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{1F000}'..='\u{1FAFF}'
            | '\u{231A}'..='\u{231B}'
            | '\u{23E9}'..='\u{23F3}'
            | '\u{23F8}'..='\u{23FA}'
            | '\u{25FD}'..='\u{25FE}'
            | '\u{2614}'..='\u{2615}'
            | '\u{2648}'..='\u{2653}'
            | '\u{267F}'
            | '\u{2693}'
            | '\u{26A1}'
            | '\u{26AA}'..='\u{26AB}'
            | '\u{26BD}'..='\u{26BE}'
            | '\u{26C4}'..='\u{26C5}'
            | '\u{26CE}'
            | '\u{26D4}'
            | '\u{26EA}'
            | '\u{26F2}'..='\u{26F3}'
            | '\u{26F5}'
            | '\u{26FA}'
            | '\u{26FD}'
            | '\u{2705}'
            | '\u{270A}'..='\u{270B}'
            | '\u{2728}'
            | '\u{274C}'
            | '\u{274E}'
            | '\u{2753}'..='\u{2755}'
            | '\u{2757}'
            | '\u{2764}'
            | '\u{2795}'..='\u{2797}'
            | '\u{27B0}'
            | '\u{27BF}'
            | '\u{2B1B}'..='\u{2B1C}'
            | '\u{2B50}'
            | '\u{2B55}'
    )
}

fn is_emoji_join_or_mod(ch: char) -> bool {
    matches!(
        ch,
        '\u{FE0F}' | '\u{200D}' | '\u{20E3}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}'
    )
}

fn set_buffer_text_with_emoji(
    fs: &FontSystem,
    buffer: &mut Buffer,
    text: &str,
    base_attrs: &cosmic_text::Attrs<'_>,
) {
    if text.is_ascii() {
        buffer.set_text(text, base_attrs, Shaping::Advanced, None);
        return;
    }
    let Some(emoji_fam) = preferred_emoji_family(fs.db()) else {
        buffer.set_text(text, base_attrs, Shaping::Advanced, None);
        return;
    };
    let mut chars: Vec<(usize, char)> = text.char_indices().collect();
    if chars.is_empty() {
        buffer.set_text(text, base_attrs, Shaping::Advanced, None);
        return;
    }
    let mut char_is_emoji = vec![false; chars.len()];
    for (i, &(_, ch)) in chars.iter().enumerate() {
        if is_base_emoji_char(ch) {
            char_is_emoji[i] = true;
        } else if ch == '\u{FE0F}' && i > 0 {
            char_is_emoji[i] = true;
            char_is_emoji[i - 1] = true;
        } else if ch == '\u{20E3}' && i > 0 {
            char_is_emoji[i] = true;
            char_is_emoji[i - 1] = true;
            if i >= 2 && chars[i - 1].1 == '\u{FE0F}' {
                char_is_emoji[i - 2] = true;
            }
        } else if is_emoji_join_or_mod(ch) && i > 0 && char_is_emoji[i - 1] {
            char_is_emoji[i] = true;
        }
    }
    // Propagate through ZWJ when followed by another emoji-like base
    for i in 1..chars.len().saturating_sub(1) {
        if chars[i].1 == '\u{200D}' && (char_is_emoji[i - 1] || char_is_emoji[i + 1]) {
            char_is_emoji[i] = true;
            char_is_emoji[i + 1] = true;
        }
    }
    let _ = &mut chars;
    if !char_is_emoji.iter().any(|&v| v) {
        buffer.set_text(text, base_attrs, Shaping::Advanced, None);
        return;
    }

    let emoji_attrs = cosmic_text::Attrs::new()
        .family(cosmic_text::Family::Name(emoji_fam))
        .weight(cosmic_text::Weight::NORMAL)
        .style(cosmic_text::Style::Normal);

    let mut spans: Vec<(&str, cosmic_text::Attrs<'_>)> = Vec::new();
    let mut run_start = chars[0].0;
    let mut cur_flag = char_is_emoji[0];
    for i in 1..chars.len() {
        if char_is_emoji[i] != cur_flag {
            let end_b = chars[i].0;
            spans.push((
                &text[run_start..end_b],
                if cur_flag {
                    emoji_attrs.clone()
                } else {
                    base_attrs.clone()
                },
            ));
            run_start = end_b;
            cur_flag = char_is_emoji[i];
        }
    }
    spans.push((
        &text[run_start..],
        if cur_flag {
            emoji_attrs
        } else {
            base_attrs.clone()
        },
    ));
    buffer.set_rich_text(spans, base_attrs, Shaping::Advanced, None);
}

fn shape_with_buffer(
    fs: &mut FontSystem,
    buffer: &mut Buffer,
    text: &str,
    options: &TextOptions,
) -> ShapedBuffer {
    // Apply metrics and wrap mode from options
    let font_size = options.font_size;
    let line_height = if options.line_height > 3.0 {
        options.line_height
    } else {
        font_size * options.line_height
    };
    buffer.set_metrics(Metrics::new(font_size, line_height));

    let wrap = match options.wrap {
        TextWrap::Word => cosmic_text::Wrap::WordOrGlyph,
        TextWrap::Character => cosmic_text::Wrap::Glyph,
        TextWrap::None => cosmic_text::Wrap::None,
    };
    buffer.set_wrap(wrap);

    // If max_width is specified in options, override current buffer width
    if let Some(mw) = options.max_width {
        let current_h = buffer.size().1.unwrap_or(10000.0);
        buffer.set_size(Some(mw), Some(current_h));
    }

    let mut final_text = text.to_string();
    if options.ellipsis
        && options.max_width.is_some()
        && options.wrap == TextWrap::None
    {
        let max_w = options.max_width.unwrap();
        let attrs = options.as_attrs();
        set_buffer_text_with_emoji(fs, buffer, text, &attrs);
        buffer.shape_until_scroll(fs, false);
        let mut original_w = 0.0f32;
        for run in buffer.layout_runs() {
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
                set_buffer_text_with_emoji(fs, buffer, &test_str, &attrs);
                buffer.shape_until_scroll(fs, false);
                let mut test_w = 0.0f32;
                for run in buffer.layout_runs() {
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

    let base_attrs = options.as_attrs();
    set_buffer_text_with_emoji(fs, buffer, &final_text, &base_attrs);

    // Apply alignment before final layout
    if let Some(alignment) = options.align {
        let align = match alignment {
            HorizontalAlignment::Left => cosmic_text::Align::Left,
            HorizontalAlignment::Center => cosmic_text::Align::Center,
            HorizontalAlignment::Right => cosmic_text::Align::Right,
            HorizontalAlignment::Justified => cosmic_text::Align::Justified,
        };
        for line in buffer.lines.iter_mut() {
            line.set_align(Some(align));
        }
    }

    buffer.shape_until_scroll(fs, false);

    let metrics = buffer.metrics();

    // Use the natural baseline of the first run as our anchor.
    // This keeps single-line Inputs "perfect".
    let mut anchor_y = metrics.font_size;
    if let Some(first_run) = buffer.layout_runs().next() {
        anchor_y = first_run.line_y - (first_run.line_i as f32 * metrics.line_height);
    }

    let mut paragraph_offsets = Vec::new();
    let mut current_offset = 0;
    for line in &buffer.lines {
        paragraph_offsets.push(current_offset);
        current_offset += line.text().len() + 1;
    }

    let mut shaped_glyphs = Vec::new();
    let mut lines = Vec::new();
    let mut max_width: f32 = 0.0;
    let mut next_paragraph_i = 0;
    let mut visual_line_i = 0;

    for run in buffer.layout_runs() {
        // Fill gaps for empty paragraphs BEFORE the current run's paragraph
        while next_paragraph_i < run.line_i {
            let start_cluster = paragraph_offsets
                .get(next_paragraph_i)
                .cloned()
                .unwrap_or(0);
            let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height);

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
        let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height);

        let line_start_idx = lines.len();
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
        let ls = options.letter_spacing;
        let has_ls = ls.abs() > 0.001 && !run.glyphs.is_empty();
        let align_factor = match options.align {
            Some(HorizontalAlignment::Center) => 0.5,
            Some(HorizontalAlignment::Right) => 1.0,
            _ => 0.0,
        };
        let extra_w = if has_ls {
            (run.glyphs.len().saturating_sub(1) as f32) * ls
        } else {
            0.0
        };
        let align_shift = -extra_w * align_factor;
        let mut tracked_min_x = f32::MAX;
        let mut tracked_max_x = f32::MIN;
        for (gi, glyph) in run.glyphs.iter().enumerate() {
            let gx = if has_ls {
                glyph.x + (gi as f32) * ls + align_shift
            } else {
                glyph.x
            };
            tracked_min_x = tracked_min_x.min(gx);
            tracked_max_x = tracked_max_x.max(gx + glyph.w);
            max_width = max_width.max(gx + glyph.w);
            let physical = glyph.physical((0.0, 0.0), sf);
            shaped_glyphs.push(ShapedGlyph {
                key: physical.cache_key,
                cluster: paragraph_offset + glyph.start,
                x: gx,
                // Force the glyph to sit on our absolute grid baseline
                y: grid_y + glyph.y,
                width: glyph.w,
                height: 0.0,
                physical_x: physical.x,
            });
        }
        if has_ls && tracked_min_x < f32::MAX {
            lines[line_start_idx].width = (tracked_max_x - tracked_min_x).max(0.0);
        }

        visual_line_i += 1;
        if next_paragraph_i <= run.line_i {
            next_paragraph_i = run.line_i + 1;
        }
    }

    // Fill trailing gaps (Empty lines at the end)
    while next_paragraph_i < buffer.lines.len() {
        let grid_y = anchor_y + (visual_line_i as f32 * metrics.line_height);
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

    let max_height = lines.len() as f32 * metrics.line_height;
    ShapedBuffer::new(shaped_glyphs, lines, max_width, max_height)
}

impl FontProvider for CosmicFontProvider {
    fn shape(&mut self, text: &str, options: &TextOptions) -> ShapedBuffer {
        self.shape(text, options)
    }

    fn shape_arc(&mut self, text: &str, options: &TextOptions) -> Arc<ShapedBuffer> {
        self.shape_arc(text, options)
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

    #[test]
    fn test_shape_cached_reuses_and_bounds_cache() {
        let font_system = Arc::new(Mutex::new(FontSystem::new()));
        let opts = TextOptions::default();

        let first = CosmicFontProvider::shape_cached_arc(&font_system, "Cache Hit Test", &opts, Some(300.0), Some(100.0));
        let second = CosmicFontProvider::shape_cached_arc(&font_system, "Cache Hit Test", &opts, Some(300.0), Some(100.0));
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(first.size(), second.size());
        assert_eq!(first.glyphs().len(), second.glyphs().len());

        // Exceed cache capacity (2048) to ensure eviction keeps it bounded without panicking
        for i in 0..2200 {
            let s = format!("Val {i}");
            let _ = CosmicFontProvider::shape_cached(&font_system, &s, &opts, Some(200.0), Some(40.0));
        }
        SHAPE_CACHE.with(|cell| {
            assert!(cell.borrow().entry_count <= 2048);
        });
    }

    #[test]
    fn test_moderniz_font_family_resolves_for_after_motion() {
        let mut provider = CosmicFontProvider::new();
        let mut opts = TextOptions::default();
        opts.font_family = Some("MODERNIZ".to_string());
        opts.font_size = 14.0;
        let buffer = provider.shape("After Motion", &opts);
        let glyphs = buffer.glyphs();
        assert_eq!(glyphs.len(), "After Motion".len());
        let first_fid = glyphs[0].key.font_id;
        assert!(glyphs.iter().all(|g| g.key.font_id == first_fid));
        let fs_arc = provider.font_system();
        let fs = fs_arc.lock().unwrap();
        let face = fs.db().face(first_fid).unwrap();
        assert!(
            face.families.iter().any(|(n, _)| n.eq_ignore_ascii_case("MODERNIZ")),
            "expected MODERNIZ face, got {:?}",
            face.families
        );
    }
}
