use cosmic_text::{CacheKey, FontSystem};
use skrifa::color::{Brush, ColorGlyph, ColorPainter, ColorStop, CompositeMode, Extend};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::{LocationRef, Size};
use skrifa::raw::types::BoundingBox;
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use tiny_skia::{
    BlendMode, Color, FillRule, FilterQuality, GradientStop, IntSize, LinearGradient, Mask, Paint,
    Path, PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect, SpreadMode, Transform,
};

/// Rasterized straight-alpha RGBA bitmap for a COLRv0/COLRv1 glyph.
pub(crate) struct ColrBitmap {
    pub width: u32,
    pub height: u32,
    pub left: i32,
    pub top: i32,
    pub rgba: Vec<u8>,
}

/// Rasterizes a COLRv0 or COLRv1 glyph (such as Android's vector `NotoColorEmoji.ttf`)
/// into straight-alpha RGBA pixels when `swash` returns empty output.
pub(crate) fn rasterize_colr_glyph(font_system: &mut FontSystem, key: CacheKey) -> Option<ColrBitmap> {
    let font_px = f32::from_bits(key.font_size_bits).max(1.0);
    let glyph_id = GlyphId::from(key.glyph_id);

    font_system
        .db()
        .with_face_data(key.font_id, |font_bytes, face_index| {
            rasterize_colr_from_bytes(font_bytes, face_index, glyph_id, font_px)
        })
        .flatten()
}

pub(crate) fn rasterize_colr_from_bytes(
    font_bytes: &[u8],
    face_index: u32,
    glyph_id: GlyphId,
    font_px: f32,
) -> Option<ColrBitmap> {
    let font = FontRef::from_index(font_bytes, face_index).ok()?;
    let color_glyph: ColorGlyph<'_> = font.color_glyphs().get(glyph_id)?;
    let upem = font.head().ok()?.units_per_em().max(1) as f32;
    let scale = font_px / upem;

    let (px_min_x, px_min_y, px_max_x, px_max_y) =
        if let Some(bb) = color_glyph.bounding_box(LocationRef::default(), Size::new(font_px)) {
            (bb.x_min, -bb.y_max, bb.x_max, -bb.y_min)
        } else {
            let mut bounds = BoundsCollector::new(&font, scale);
            let _ = color_glyph.paint(LocationRef::default(), &mut bounds);
            bounds.finish()?
        };

    if !px_min_x.is_finite()
        || !px_min_y.is_finite()
        || !px_max_x.is_finite()
        || !px_max_y.is_finite()
        || px_max_x <= px_min_x
        || px_max_y <= px_min_y
    {
        return None;
    }

    let x0 = px_min_x.floor() as i32 - 1;
    let y0 = px_min_y.floor() as i32 - 1;
    let x1 = px_max_x.ceil() as i32 + 1;
    let y1 = px_max_y.ceil() as i32 + 1;
    let width = (x1 - x0).clamp(1, 1024) as u32;
    let height = (y1 - y0).clamp(1, 1024) as u32;

    let base_transform =
        Transform::from_row(scale, 0.0, 0.0, -scale, -(x0 as f32), -(y0 as f32));
    let mut painter = SkiaColrPainter::new(&font, width, height, base_transform)?;
    color_glyph.paint(LocationRef::default(), &mut painter).ok()?;

    let final_pixmap = painter.into_pixmap()?;
    let rgba = premul_to_straight_rgba(final_pixmap.data());
    if rgba.chunks_exact(4).all(|c| c[3] == 0) {
        return None;
    }

    Some(ColrBitmap {
        width,
        height,
        left: x0,
        top: -y0,
        rgba,
    })
}

fn premul_to_straight_rgba(src: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; src.len()];
    for (dst, px) in out.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let a = px[3];
        if a == 0 {
            continue;
        }
        if a == 255 {
            dst.copy_from_slice(px);
        } else {
            let inv_a = 255.0 / a as f32;
            dst[0] = ((px[0] as f32 * inv_a).round()).clamp(0.0, 255.0) as u8;
            dst[1] = ((px[1] as f32 * inv_a).round()).clamp(0.0, 255.0) as u8;
            dst[2] = ((px[2] as f32 * inv_a).round()).clamp(0.0, 255.0) as u8;
            dst[3] = a;
        }
    }
    out
}

#[derive(Default)]
struct SkiaPen {
    pb: PathBuilder,
}

impl OutlinePen for SkiaPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.pb.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.pb.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

fn build_glyph_path(font: &FontRef<'_>, glyph_id: GlyphId) -> Option<Path> {
    let outline = font.outline_glyphs().get(glyph_id)?;
    let mut pen = SkiaPen::default();
    let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
    outline.draw(settings, &mut pen).ok()?;
    pen.pb.finish()
}

fn to_skia_transform(t: skrifa::color::Transform) -> Transform {
    Transform::from_row(t.xx, t.yx, t.xy, t.yy, t.dx, t.dy)
}

fn map_extend(extend: Extend) -> SpreadMode {
    match extend {
        Extend::Pad => SpreadMode::Pad,
        Extend::Repeat => SpreadMode::Repeat,
        Extend::Reflect => SpreadMode::Reflect,
        _ => SpreadMode::Pad,
    }
}

fn map_composite_mode(mode: CompositeMode) -> BlendMode {
    match mode {
        CompositeMode::Clear => BlendMode::Clear,
        CompositeMode::Src => BlendMode::Source,
        CompositeMode::Dest => BlendMode::Destination,
        CompositeMode::SrcOver => BlendMode::SourceOver,
        CompositeMode::DestOver => BlendMode::DestinationOver,
        CompositeMode::SrcIn => BlendMode::SourceIn,
        CompositeMode::DestIn => BlendMode::DestinationIn,
        CompositeMode::SrcOut => BlendMode::SourceOut,
        CompositeMode::DestOut => BlendMode::DestinationOut,
        CompositeMode::SrcAtop => BlendMode::SourceAtop,
        CompositeMode::DestAtop => BlendMode::DestinationAtop,
        CompositeMode::Xor => BlendMode::Xor,
        CompositeMode::Plus => BlendMode::Plus,
        CompositeMode::Screen => BlendMode::Screen,
        CompositeMode::Overlay => BlendMode::Overlay,
        CompositeMode::Darken => BlendMode::Darken,
        CompositeMode::Lighten => BlendMode::Lighten,
        CompositeMode::ColorDodge => BlendMode::ColorDodge,
        CompositeMode::ColorBurn => BlendMode::ColorBurn,
        CompositeMode::HardLight => BlendMode::HardLight,
        CompositeMode::SoftLight => BlendMode::SoftLight,
        CompositeMode::Difference => BlendMode::Difference,
        CompositeMode::Exclusion => BlendMode::Exclusion,
        CompositeMode::Multiply => BlendMode::Multiply,
        CompositeMode::HslHue => BlendMode::Hue,
        CompositeMode::HslSaturation => BlendMode::Saturation,
        CompositeMode::HslColor => BlendMode::Color,
        CompositeMode::HslLuminosity => BlendMode::Luminosity,
        _ => BlendMode::SourceOver,
    }
}

fn lookup_palette_color(font: &FontRef<'_>, palette_index: u16, extra_alpha: f32) -> Color {
    let alpha_mul = extra_alpha.clamp(0.0, 1.0);
    if palette_index == 0xFFFF {
        return Color::from_rgba(1.0, 1.0, 1.0, alpha_mul).unwrap_or(Color::WHITE);
    }
    if let Ok(cpal) = font.cpal() {
        let num_entries = cpal.num_palette_entries() as usize;
        if num_entries > 0 {
            let start = cpal
                .color_record_indices()
                .first()
                .map(|v| v.get() as usize)
                .unwrap_or(0);
            if let Some(Ok(records)) = cpal.color_records_array() {
                if let Some(rec) = records.get(start + palette_index as usize) {
                    let a = (rec.alpha as f32 / 255.0) * alpha_mul;
                    return Color::from_rgba8(
                        rec.red,
                        rec.green,
                        rec.blue,
                        (a * 255.0).round().clamp(0.0, 255.0) as u8,
                    );
                }
            }
        }
    }
    Color::from_rgba(1.0, 1.0, 1.0, alpha_mul).unwrap_or(Color::WHITE)
}

fn build_stops(font: &FontRef<'_>, stops: &[ColorStop]) -> Vec<(f32, Color)> {
    let mut out: Vec<(f32, Color)> = stops
        .iter()
        .map(|s| {
            (
                s.offset.clamp(0.0, 1.0),
                lookup_palette_color(font, s.palette_index, s.alpha),
            )
        })
        .collect();
    out.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    out
}

fn to_skia_stops(stops: &[(f32, Color)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|&(pos, col)| GradientStop::new(pos, col))
        .collect()
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::from_rgba(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        a.alpha() + (b.alpha() - a.alpha()) * t,
    )
    .unwrap_or(a)
}

fn sample_stops(stops: &[(f32, Color)], raw_t: f32, extend: Extend) -> Color {
    if stops.is_empty() {
        return Color::TRANSPARENT;
    }
    if stops.len() == 1 {
        return stops[0].1;
    }
    let t = match extend {
        Extend::Repeat => raw_t.rem_euclid(1.0),
        Extend::Reflect => {
            let p = raw_t.rem_euclid(2.0);
            if p <= 1.0 {
                p
            } else {
                2.0 - p
            }
        }
        _ => raw_t.clamp(0.0, 1.0),
    };
    if t <= stops[0].0 {
        return stops[0].1;
    }
    for win in stops.windows(2) {
        let (p0, c0) = win[0];
        let (p1, c1) = win[1];
        if t <= p1 {
            let span = (p1 - p0).max(1e-6);
            return lerp_color(c0, c1, (t - p0) / span);
        }
    }
    stops[stops.len() - 1].1
}

struct BoundsCollector<'a> {
    font: &'a FontRef<'a>,
    transforms: Vec<Transform>,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
    any: bool,
}

impl<'a> BoundsCollector<'a> {
    fn new(font: &'a FontRef<'a>, scale: f32) -> Self {
        Self {
            font,
            transforms: vec![Transform::from_scale(scale, -scale)],
            min_x: f32::MAX,
            min_y: f32::MAX,
            max_x: f32::MIN,
            max_y: f32::MIN,
            any: false,
        }
    }

    fn current_transform(&self) -> Transform {
        self.transforms.last().copied().unwrap_or_default()
    }

    fn include_path(&mut self, path: &Path) {
        if let Some(transformed) = path.clone().transform(self.current_transform()) {
            let b = transformed.bounds();
            self.min_x = self.min_x.min(b.left());
            self.min_y = self.min_y.min(b.top());
            self.max_x = self.max_x.max(b.right());
            self.max_y = self.max_y.max(b.bottom());
            self.any = true;
        }
    }

    fn finish(self) -> Option<(f32, f32, f32, f32)> {
        self.any
            .then_some((self.min_x, self.min_y, self.max_x, self.max_y))
    }
}

impl ColorPainter for BoundsCollector<'_> {
    fn push_transform(&mut self, transform: skrifa::color::Transform) {
        let next = self.current_transform().pre_concat(to_skia_transform(transform));
        self.transforms.push(next);
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        if let Some(path) = build_glyph_path(self.font, glyph_id) {
            self.include_path(&path);
        }
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        if let Some(rect) = Rect::from_ltrb(
            clip_box.x_min.min(clip_box.x_max),
            clip_box.y_min.min(clip_box.y_max),
            clip_box.x_min.max(clip_box.x_max),
            clip_box.y_min.max(clip_box.y_max),
        ) {
            self.include_path(&PathBuilder::from_rect(rect));
        }
    }

    fn pop_clip(&mut self) {}

    fn fill(&mut self, _brush: Brush<'_>) {}

    fn fill_glyph(
        &mut self,
        glyph_id: GlyphId,
        _brush_transform: Option<skrifa::color::Transform>,
        _brush: Brush<'_>,
    ) {
        if let Some(path) = build_glyph_path(self.font, glyph_id) {
            self.include_path(&path);
        }
    }

    fn push_layer(&mut self, _composite_mode: CompositeMode) {}
}

struct SkiaColrPainter<'a> {
    font: &'a FontRef<'a>,
    width: u32,
    height: u32,
    transforms: Vec<Transform>,
    clips: Vec<Option<Mask>>,
    layers: Vec<(Pixmap, BlendMode)>,
}

impl<'a> SkiaColrPainter<'a> {
    fn new(font: &'a FontRef<'a>, width: u32, height: u32, base_transform: Transform) -> Option<Self> {
        let root = Pixmap::new(width, height)?;
        Some(Self {
            font,
            width,
            height,
            transforms: vec![base_transform],
            clips: Vec::new(),
            layers: vec![(root, BlendMode::SourceOver)],
        })
    }

    fn into_pixmap(mut self) -> Option<Pixmap> {
        while self.layers.len() > 1 {
            self.pop_layer();
        }
        self.layers.pop().map(|(p, _)| p)
    }

    fn current_transform(&self) -> Transform {
        self.transforms.last().copied().unwrap_or_default()
    }

    fn current_clip(&self) -> Option<&Mask> {
        self.clips.last().and_then(|c| c.as_ref())
    }

    fn push_clip_path(&mut self, path: &Path) {
        let xform = self.current_transform();
        let next_mask = if let Some(prev) = self.current_clip() {
            let mut mask = IntSize::from_wh(self.width, self.height)
                .and_then(|sz| Mask::from_vec(prev.data().to_vec(), sz));
            if let Some(ref mut m) = mask {
                m.intersect_path(path, FillRule::Winding, true, xform);
            }
            mask
        } else {
            let mut mask = Mask::new(self.width, self.height);
            if let Some(ref mut m) = mask {
                m.fill_path(path, FillRule::Winding, true, xform);
            }
            mask
        };
        self.clips.push(next_mask);
    }

    fn draw_path_with_brush(&mut self, path: &Path, path_xform: Transform, brush_xform: Transform, brush: Brush<'_>) {
        if let Brush::SweepGradient {
            c0,
            start_angle,
            end_angle,
            color_stops,
            extend,
        } = brush
        {
            self.draw_sweep_gradient(path, path_xform, brush_xform, c0.x, c0.y, start_angle, end_angle, color_stops, extend);
            return;
        }

        let Some((pixmap, _)) = self.layers.last_mut() else {
            return;
        };
        let Some(shader) = make_brush_shader(self.font, brush, brush_xform) else {
            return;
        };
        let paint = Paint {
            shader,
            blend_mode: BlendMode::SourceOver,
            anti_alias: true,
            ..Paint::default()
        };
        let clip_mask = self.clips.last().and_then(|c| c.as_ref());
        pixmap.fill_path(path, &paint, FillRule::Winding, path_xform, clip_mask);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_sweep_gradient(
        &mut self,
        path: &Path,
        path_xform: Transform,
        brush_xform: Transform,
        cx: f32,
        cy: f32,
        start_angle: f32,
        end_angle: f32,
        color_stops: &[ColorStop],
        extend: Extend,
    ) {
        let stops = build_stops(self.font, color_stops);
        if stops.is_empty() {
            return;
        }
        let Some(inv_brush) = brush_xform.invert() else {
            return;
        };
        let mut sweep_mask = match Mask::new(self.width, self.height) {
            Some(m) => m,
            None => return,
        };
        sweep_mask.fill_path(path, FillRule::Winding, true, path_xform);
        if let Some(clip) = self.clips.last().and_then(|c| c.as_ref()) {
            for (dst, src) in sweep_mask.data_mut().iter_mut().zip(clip.data().iter()) {
                *dst = (((*dst as u16) * (*src as u16) + 127) / 255) as u8;
            }
        }
        let Some(mut tmp) = Pixmap::new(self.width, self.height) else {
            return;
        };
        let span_deg = end_angle - start_angle;
        let data = tmp.data_mut();
        let mask_data = sweep_mask.data();
        for y in 0..self.height {
            for x in 0..self.width {
                let idx = (y * self.width + x) as usize;
                let cov = mask_data[idx];
                if cov == 0 {
                    continue;
                }
                let mut pt = Point::from_xy(x as f32 + 0.5, y as f32 + 0.5);
                inv_brush.map_point(&mut pt);
                let mut angle_deg = (pt.y - cy).atan2(pt.x - cx).to_degrees().rem_euclid(360.0);
                // COLRv1 sweep angles can shift across 360 boundary
                let raw_t = if span_deg.abs() < 1e-4 {
                    0.0
                } else {
                    if angle_deg < start_angle && (angle_deg + 360.0) <= end_angle.max(start_angle) {
                        angle_deg += 360.0;
                    }
                    (angle_deg - start_angle) / span_deg
                };
                let col = sample_stops(&stops, raw_t, extend);
                let a = (col.alpha() * (cov as f32 / 255.0)).clamp(0.0, 1.0);
                let off = idx * 4;
                data[off] = (col.red() * a * 255.0).round().clamp(0.0, 255.0) as u8;
                data[off + 1] = (col.green() * a * 255.0).round().clamp(0.0, 255.0) as u8;
                data[off + 2] = (col.blue() * a * 255.0).round().clamp(0.0, 255.0) as u8;
                data[off + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
        if let Some((pixmap, _)) = self.layers.last_mut() {
            pixmap.draw_pixmap(
                0,
                0,
                tmp.as_ref(),
                &PixmapPaint::default(),
                Transform::identity(),
                None,
            );
        }
    }
}

fn make_brush_shader(
    font: &FontRef<'_>,
    brush: Brush<'_>,
    brush_xform: Transform,
) -> Option<tiny_skia::Shader<'static>> {
    match brush {
        Brush::Solid { palette_index, alpha } => {
            Some(tiny_skia::Shader::SolidColor(lookup_palette_color(font, palette_index, alpha)))
        }
        Brush::LinearGradient {
            p0,
            p1,
            color_stops,
            extend,
        } => {
            let stops = build_stops(font, color_stops);
            LinearGradient::new(
                Point::from_xy(p0.x, p0.y),
                Point::from_xy(p1.x, p1.y),
                to_skia_stops(&stops),
                map_extend(extend),
                brush_xform,
            )
        }
        Brush::RadialGradient {
            c0,
            r0,
            c1,
            r1,
            color_stops,
            extend,
        } => {
            let mut stops = build_stops(font, color_stops);
            if stops.is_empty() {
                return None;
            }
            let mut start_p = Point::from_xy(c0.x, c0.y);
            let mut start_r = r0;
            let mut end_p = Point::from_xy(c1.x, c1.y);
            let mut end_r = r1;
            if start_r < 0.0 || end_r < 0.0 {
                if (end_r - start_r).abs() < 1e-5 || (start_r < 0.0 && end_r <= 0.0) {
                    return Some(tiny_skia::Shader::SolidColor(stops.last()?.1));
                }
                if start_r < 0.0 && end_r > 0.0 {
                    let t_cut = (-start_r / (end_r - start_r)).clamp(0.0, 1.0);
                    let cut_col = sample_stops(&stops, t_cut, extend);
                    start_p = Point::from_xy(
                        c0.x + (c1.x - c0.x) * t_cut,
                        c0.y + (c1.y - c0.y) * t_cut,
                    );
                    start_r = 0.0;
                    let mut rem: Vec<(f32, Color)> = vec![(0.0, cut_col)];
                    for (pos, col) in stops {
                        if pos > t_cut {
                            let nt = ((pos - t_cut) / (1.0 - t_cut).max(1e-5)).clamp(0.0, 1.0);
                            rem.push((nt, col));
                        }
                    }
                    stops = rem;
                } else if end_r < 0.0 && start_r > 0.0 {
                    let t_cut = (-start_r / (end_r - start_r)).clamp(0.0, 1.0);
                    let cut_col = sample_stops(&stops, t_cut, extend);
                    end_p = Point::from_xy(
                        c0.x + (c1.x - c0.x) * t_cut,
                        c0.y + (c1.y - c0.y) * t_cut,
                    );
                    end_r = 0.0;
                    let mut rem: Vec<(f32, Color)> = stops
                        .into_iter()
                        .filter(|(pos, _)| *pos < t_cut)
                        .map(|(pos, col)| ((pos / t_cut.max(1e-5)).clamp(0.0, 1.0), col))
                        .collect();
                    rem.push((1.0, cut_col));
                    stops = rem;
                }
            }
            RadialGradient::new(
                start_p,
                start_r.max(0.0),
                end_p,
                end_r.max(0.0),
                to_skia_stops(&stops),
                map_extend(extend),
                brush_xform,
            )
            .or_else(|| Some(tiny_skia::Shader::SolidColor(Color::TRANSPARENT)))
        }
        Brush::SweepGradient { .. } => None,
    }
}

impl ColorPainter for SkiaColrPainter<'_> {
    fn push_transform(&mut self, transform: skrifa::color::Transform) {
        let next = self.current_transform().pre_concat(to_skia_transform(transform));
        self.transforms.push(next);
    }

    fn pop_transform(&mut self) {
        if self.transforms.len() > 1 {
            self.transforms.pop();
        }
    }

    fn push_clip_glyph(&mut self, glyph_id: GlyphId) {
        if let Some(path) = build_glyph_path(self.font, glyph_id) {
            self.push_clip_path(&path);
        } else {
            self.clips.push(Mask::new(self.width, self.height));
        }
    }

    fn push_clip_box(&mut self, clip_box: BoundingBox<f32>) {
        if let Some(rect) = Rect::from_ltrb(
            clip_box.x_min.min(clip_box.x_max),
            clip_box.y_min.min(clip_box.y_max),
            clip_box.x_min.max(clip_box.x_max),
            clip_box.y_min.max(clip_box.y_max),
        ) {
            self.push_clip_path(&PathBuilder::from_rect(rect));
        } else {
            self.clips.push(Mask::new(self.width, self.height));
        }
    }

    fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn fill(&mut self, brush: Brush<'_>) {
        let Some(rect) = Rect::from_xywh(0.0, 0.0, self.width as f32, self.height as f32) else {
            return;
        };
        let path = PathBuilder::from_rect(rect);
        let brush_xform = self.current_transform();
        self.draw_path_with_brush(&path, Transform::identity(), brush_xform, brush);
    }

    fn fill_glyph(
        &mut self,
        glyph_id: GlyphId,
        brush_transform: Option<skrifa::color::Transform>,
        brush: Brush<'_>,
    ) {
        let Some(path) = build_glyph_path(self.font, glyph_id) else {
            return;
        };
        let cur = self.current_transform();
        let brush_xform = match brush_transform {
            Some(bt) => cur.pre_concat(to_skia_transform(bt)),
            None => cur,
        };
        self.draw_path_with_brush(&path, cur, brush_xform, brush);
    }

    fn push_layer(&mut self, composite_mode: CompositeMode) {
        if let Some(pix) = Pixmap::new(self.width, self.height) {
            self.layers.push((pix, map_composite_mode(composite_mode)));
        }
    }

    fn pop_layer(&mut self) {
        if self.layers.len() > 1 {
            if let Some((top, mode)) = self.layers.pop() {
                if let Some((dst, _)) = self.layers.last_mut() {
                    let paint = PixmapPaint {
                        opacity: 1.0,
                        blend_mode: mode,
                        quality: FilterQuality::Nearest,
                    };
                    dst.draw_pixmap(0, 0, top.as_ref(), &paint, Transform::identity(), None);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skrifa::MetadataProvider;

    #[test]
    fn android_colrv1_emoji_font_rasterizes_non_empty_color_pixels() {
        let p = std::path::Path::new(
            "/home/kabir/.gemini/antigravity/brain/5cf70acc-a300-40a2-a3c0-cb12d675edf1/scratch/android_emoji.ttf",
        );
        if !p.exists() {
            return;
        }
        let bytes = std::fs::read(p).unwrap();
        let font = FontRef::from_index(&bytes, 0).unwrap();
        let cm = font.charmap();
        for ch in ['🔥', '😀', '❤', '👍'] {
            let gid = cm.map(ch).expect("emoji glyph missing from android NotoColorEmoji.ttf");
            let bmp = rasterize_colr_from_bytes(&bytes, 0, gid, 48.0)
                .unwrap_or_else(|| panic!("COLRv1 rasterizer returned None for {ch}"));
            assert!(bmp.width > 10 && bmp.height > 10, "{ch} too small: {}x{}", bmp.width, bmp.height);
            let non_zero = bmp.rgba.chunks_exact(4).filter(|c| c[3] > 20).count();
            assert!(non_zero > 50, "{ch} had too few opaque pixels: {non_zero}");
        }
    }
}
