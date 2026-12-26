//! Colour glyphs. Vector fonts (COLR v0/v1) are recorded once as drawing steps
//! and rasterised at a few sizes, so an emoji is as cheap as a small picture and
//! still sharp when it fills the frame. Bitmap fonts (sbix, CBDT) work as well.
use crate::font::EM;
use std::sync::OnceLock;
use tiny_skia::*;
use ttf_parser::{colr, Face, GlyphId, RgbaColor};

enum Op {
    Push(Path),
    Pop,
    Layer(BlendMode),
    PopLayer,
    Fill(Option<Path>, Shader<'static>),
}

enum Art {
    Vector(Vec<Op>),
    Bitmap(Pixmap),
}

pub struct ColorGlyph {
    art: Art,
    /// Drawn area in outline units, y down.
    pub area: Rect,
    levels: [OnceLock<Pixmap>; 6],
}

struct Rec<'f> {
    face: &'f Face<'static>,
    k: f32,
    ts: Vec<Transform>,
    last: Option<Path>,
    ops: Vec<Op>,
    clips: usize,
}

struct Pb(PathBuilder);
impl ttf_parser::OutlineBuilder for Pb {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, b, x, y)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, b, c, d, x, y)
    }
    fn close(&mut self) {
        self.0.close()
    }
}

fn rgba(c: RgbaColor) -> Color {
    Color::from_rgba8(c.red, c.green, c.blue, c.alpha)
}
fn spread(e: colr::GradientExtend) -> SpreadMode {
    match e {
        colr::GradientExtend::Pad => SpreadMode::Pad,
        colr::GradientExtend::Repeat => SpreadMode::Repeat,
        colr::GradientExtend::Reflect => SpreadMode::Reflect,
    }
}
fn stops(i: impl Iterator<Item = colr::ColorStop>) -> Vec<GradientStop> {
    let mut v: Vec<_> = i.map(|s| (s.stop_offset, s.color)).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    v.into_iter().map(|(o, c)| GradientStop::new(o, rgba(c))).collect()
}

impl Rec<'_> {
    fn top(&self) -> Transform {
        *self.ts.last().unwrap()
    }
}

impl<'a> colr::Painter<'a> for Rec<'_> {
    fn outline_glyph(&mut self, g: GlyphId) {
        let mut b = Pb(PathBuilder::new());
        self.face.outline_glyph(g, &mut b);
        self.last = b.0.finish().and_then(|p| p.transform(self.top()));
    }
    fn paint(&mut self, p: colr::Paint<'a>) {
        let t = self.top();
        let pt = Point::from_xy;
        let sh = match &p {
            colr::Paint::Solid(c) => Some(Shader::SolidColor(rgba(*c))),
            colr::Paint::LinearGradient(g) => {
                // The third point tilts the bands: project p1 onto the normal of p0-p2.
                let (dx, dy) = (g.x2 - g.x0, g.y2 - g.y0);
                let (ax, ay) = (g.x1 - g.x0, g.y1 - g.y0);
                let (nx, ny) = (dy, -dx);
                let q = nx * nx + ny * ny;
                let (x1, y1) = if q > 0.0 {
                    let f = (ax * nx + ay * ny) / q;
                    (g.x0 + nx * f, g.y0 + ny * f)
                } else {
                    (g.x1, g.y1)
                };
                LinearGradient::new(pt(g.x0, g.y0), pt(x1, y1), stops(g.stops(0, &[])), spread(g.extend), t)
            }
            colr::Paint::RadialGradient(g) => {
                RadialGradient::new(pt(g.x0, g.y0), g.r0, pt(g.x1, g.y1), g.r1, stops(g.stops(0, &[])), spread(g.extend), t)
            }
            colr::Paint::SweepGradient(g) => SweepGradient::new(
                pt(g.center_x, g.center_y),
                g.start_angle,
                g.end_angle,
                stops(g.stops(0, &[])),
                spread(g.extend),
                t,
            ),
        };
        if let Some(sh) = sh {
            let path = if self.clips == 0 { self.last.clone() } else { None };
            self.ops.push(Op::Fill(path, sh));
        }
    }
    fn push_clip(&mut self) {
        // An empty clip hides everything drawn inside it.
        let none = || PathBuilder::from_rect(Rect::from_xywh(-9e5, -9e5, 1.0, 1.0).unwrap());
        self.ops.push(Op::Push(self.last.clone().unwrap_or_else(none)));
        self.clips += 1;
    }
    fn push_clip_box(&mut self, b: colr::ClipBox) {
        let r = Rect::from_ltrb(b.x_min, b.y_min, b.x_max, b.y_max).unwrap_or(Rect::from_xywh(0.0, 0.0, 1.0, 1.0).unwrap());
        let p = PathBuilder::from_rect(r);
        self.ops.push(Op::Push(p.transform(self.top()).unwrap()));
        self.clips += 1;
    }
    fn pop_clip(&mut self) {
        self.ops.push(Op::Pop);
        self.clips -= 1;
    }
    fn push_layer(&mut self, m: colr::CompositeMode) {
        use colr::CompositeMode as C;
        self.ops.push(Op::Layer(match m {
            C::Clear => BlendMode::Clear,
            C::Source => BlendMode::Source,
            C::Destination => BlendMode::Destination,
            C::DestinationOver => BlendMode::DestinationOver,
            C::SourceIn => BlendMode::SourceIn,
            C::DestinationIn => BlendMode::DestinationIn,
            C::SourceOut => BlendMode::SourceOut,
            C::DestinationOut => BlendMode::DestinationOut,
            C::SourceAtop => BlendMode::SourceAtop,
            C::DestinationAtop => BlendMode::DestinationAtop,
            C::Xor => BlendMode::Xor,
            C::Plus => BlendMode::Plus,
            C::Screen => BlendMode::Screen,
            C::Overlay => BlendMode::Overlay,
            C::Darken => BlendMode::Darken,
            C::Lighten => BlendMode::Lighten,
            C::ColorDodge => BlendMode::ColorDodge,
            C::ColorBurn => BlendMode::ColorBurn,
            C::HardLight => BlendMode::HardLight,
            C::SoftLight => BlendMode::SoftLight,
            C::Difference => BlendMode::Difference,
            C::Exclusion => BlendMode::Exclusion,
            C::Multiply => BlendMode::Multiply,
            C::Hue => BlendMode::Hue,
            C::Saturation => BlendMode::Saturation,
            C::Color => BlendMode::Color,
            C::Luminosity => BlendMode::Luminosity,
            _ => BlendMode::SourceOver,
        }));
    }
    fn pop_layer(&mut self) {
        self.ops.push(Op::PopLayer)
    }
    fn push_transform(&mut self, t: ttf_parser::Transform) {
        let n = self.top().pre_concat(Transform::from_row(t.a, t.b, t.c, t.d, t.e, t.f));
        self.ts.push(n);
    }
    fn pop_transform(&mut self) {
        self.ts.pop();
    }
}

impl ColorGlyph {
    pub fn new(face: &Face<'static>, gid: u16) -> Option<ColorGlyph> {
        let g = GlyphId(gid);
        let k = EM / face.units_per_em() as f32;
        if face.is_color_glyph(g) {
            let mut r = Rec { face, k, ts: vec![Transform::from_scale(k, -k)], last: None, ops: vec![], clips: 0 };
            face.paint_color_glyph(g, 0, RgbaColor::new(0, 0, 0, 255), &mut r)?;
            let _ = r.k;
            let mut b: Option<Rect> = None;
            // Only glyph clips and fills count: clip boxes are looser than the art.
            for o in &r.ops {
                let p = match o {
                    Op::Push(p) => p.bounds(),
                    Op::Fill(Some(p), _) => p.bounds(),
                    _ => continue,
                };
                if p.left() < -8e5 {
                    continue;
                }
                b = Some(b.map_or(p, |q| {
                    Rect::from_ltrb(
                        q.left().min(p.left()),
                        q.top().min(p.top()),
                        q.right().max(p.right()),
                        q.bottom().max(p.bottom()),
                    )
                    .unwrap()
                }));
            }
            return Some(ColorGlyph { art: Art::Vector(r.ops), area: b?, levels: Default::default() });
        }
        let i = face.glyph_raster_image(g, 512)?;
        if i.format != ttf_parser::RasterImageFormat::PNG {
            return None;
        }
        let img = Pixmap::decode_png(i.data).ok()?;
        let s = EM / i.pixels_per_em as f32;
        let (w, h) = (img.width() as f32 * s, img.height() as f32 * s);
        let area = Rect::from_xywh(i.x as f32 * s, -(i.y as f32) * s - h, w, h)?;
        Some(ColorGlyph { art: Art::Bitmap(img), area, levels: Default::default() })
    }

    /// The picture at a resolution that suits `size` device pixels.
    pub fn image(&self, size: f32) -> &Pixmap {
        let ops = match &self.art {
            Art::Bitmap(p) => return p,
            Art::Vector(o) => o,
        };
        let l = ((size / 64.0).max(1.0).log2().ceil() as usize).min(5);
        self.levels[l].get_or_init(|| {
            let px = (64 << l) as f32;
            let s = px / self.area.width().max(self.area.height());
            let (w, h) = ((self.area.width() * s).ceil().max(1.0) as u32, (self.area.height() * s).ceil().max(1.0) as u32);
            let ts = Transform::from_scale(w as f32 / self.area.width(), h as f32 / self.area.height())
                .pre_translate(-self.area.left(), -self.area.top());
            draw(ops, w, h, ts)
        })
    }
}

fn draw(ops: &[Op], w: u32, h: u32, ts: Transform) -> Pixmap {
    let mut stack = vec![(Pixmap::new(w, h).unwrap(), BlendMode::SourceOver)];
    let mut clips: Vec<&Path> = vec![];
    let whole = PathBuilder::from_rect(Rect::from_xywh(0.0, 0.0, w as f32, h as f32).unwrap());
    for o in ops {
        match o {
            Op::Push(p) => clips.push(p),
            Op::Pop => {
                clips.pop();
            }
            Op::Layer(m) => stack.push((Pixmap::new(w, h).unwrap(), *m)),
            Op::PopLayer => {
                let (p, m) = stack.pop().unwrap();
                let paint = PixmapPaint { opacity: 1.0, blend_mode: m, quality: FilterQuality::Nearest };
                stack.last_mut().unwrap().0.draw_pixmap(0, 0, p.as_ref(), &paint, Transform::identity(), None);
            }
            Op::Fill(p, sh) => {
                let paint = Paint { shader: sh.clone(), anti_alias: true, ..Default::default() };
                // The innermost clip is the shape itself; outer ones become a mask.
                let n = clips.len().saturating_sub(p.is_none() as usize);
                let mut mask: Option<Mask> = None;
                for c in &clips[..n] {
                    match &mut mask {
                        None => {
                            let mut m = Mask::new(w, h).unwrap();
                            m.fill_path(c, FillRule::Winding, true, ts);
                            mask = Some(m)
                        }
                        Some(m) => m.intersect_path(c, FillRule::Winding, true, ts),
                    }
                }
                let out = &mut stack.last_mut().unwrap().0;
                match p.as_ref().or(clips.last().copied()) {
                    Some(q) => out.fill_path(q, &paint, FillRule::Winding, ts, mask.as_ref()),
                    None => {
                        if let Some(all) = ts.invert().and_then(|i| whole.clone().transform(i)) {
                            out.fill_path(&all, &paint, FillRule::Winding, ts, None)
                        }
                    }
                }
            }
        }
    }
    stack.swap_remove(0).0
}

/// Draw `img` onto a quadrilateral (corner order: tl, tr, br, bl) with correct
/// perspective, for emoji that turn in 3-D.
pub fn quad(out: &mut Pixmap, img: &Pixmap, q: [Point; 4], op: f32) {
    // Homography from the unit square to the quad (Heckbert).
    let (x, y) = (q.map(|p| p.x as f64), q.map(|p| p.y as f64));
    let (dx1, dx2, dx3) = (x[1] - x[2], x[3] - x[2], x[0] - x[1] + x[2] - x[3]);
    let (dy1, dy2, dy3) = (y[1] - y[2], y[3] - y[2], y[0] - y[1] + y[2] - y[3]);
    let det = dx1 * dy2 - dx2 * dy1;
    if det.abs() < 1e-3 {
        return;
    }
    let g = (dx3 * dy2 - dx2 * dy3) / det;
    let h = (dx1 * dy3 - dx3 * dy1) / det;
    let m = [
        [x[1] - x[0] + g * x[1], x[3] - x[0] + h * x[3], x[0]],
        [y[1] - y[0] + g * y[1], y[3] - y[0] + h * y[3], y[0]],
        [g, h, 1.0],
    ];
    let c = |a: usize, b: usize, i: usize, j: usize| m[a][i] * m[b][j] - m[a][j] * m[b][i];
    let inv = [
        [c(1, 2, 1, 2), -c(0, 2, 1, 2), c(0, 1, 1, 2)],
        [-c(1, 2, 0, 2), c(0, 2, 0, 2), -c(0, 1, 0, 2)],
        [c(1, 2, 0, 1), -c(0, 2, 0, 1), c(0, 1, 0, 1)],
    ];
    let lo = |v: [f64; 4]| v.iter().cloned().fold(f64::MAX, f64::min).floor().max(0.0) as i32;
    let hi = |v: [f64; 4], n: u32| (v.iter().cloned().fold(f64::MIN, f64::max).ceil() as i32).clamp(0, n as i32);
    let (w, iw, ih) = (out.width() as usize, img.width() as f32, img.height() as f32);
    let (x1, y1) = (hi(x, out.width()), hi(y, out.height()));
    for py in lo(y)..y1 {
        for px in lo(x)..x1 {
            let (a, b) = (px as f64 + 0.5, py as f64 + 0.5);
            let k = |r: usize| inv[r][0] * a + inv[r][1] * b + inv[r][2];
            let z = k(2);
            let (u, v) = ((k(0) / z) as f32 * iw, (k(1) / z) as f32 * ih);
            if !(u > -0.5 && v > -0.5 && u < iw + 0.5 && v < ih + 0.5) {
                continue;
            }
            let s = crate::raster::sample(img, u, v);
            if s[3] <= 0.0 {
                continue;
            }
            let i = (py as usize * w + px as usize) * 4;
            let d = &mut out.data_mut()[i..i + 4];
            let ia = 1.0 - s[3] * op / 255.0;
            for j in 0..4 {
                d[j] = (s[j] * op + d[j] as f32 * ia).min(255.0) as u8;
            }
        }
    }
}

/// Whether a grapheme should use the colour font even if the text font has it.
pub fn is_emoji(g: &str) -> bool {
    if g.contains('\u{fe0e}') {
        return false;
    }
    if g.contains('\u{fe0f}') || g.contains('\u{20e3}') {
        return true;
    }
    g.chars().any(|c| {
        matches!(c as u32,
            0x1F300..=0x1FAFF | 0x1F1E6..=0x1F1FF | 0x1F004 | 0x1F0CF | 0x1F18E | 0x1F191..=0x1F19A | 0x1F201 | 0x1F21A
            | 0x1F22F | 0x1F232..=0x1F236 | 0x1F238..=0x1F23A | 0x1F250 | 0x1F251 | 0x231A | 0x231B | 0x23E9..=0x23EC
            | 0x23F0 | 0x23F3 | 0x25FD | 0x25FE | 0x2614 | 0x2615 | 0x2648..=0x2653 | 0x267F | 0x2693 | 0x26A1 | 0x26AA
            | 0x26AB | 0x26BD | 0x26BE | 0x26C4 | 0x26C5 | 0x26CE | 0x26D4 | 0x26EA | 0x26F2 | 0x26F3 | 0x26F5 | 0x26FA
            | 0x26FD | 0x2705 | 0x270A | 0x270B | 0x2728 | 0x274C | 0x274E | 0x2753..=0x2755 | 0x2757 | 0x2764
            | 0x2795..=0x2797 | 0x27B0 | 0x27BF | 0x2B1B | 0x2B1C | 0x2B50 | 0x2B55)
    })
}
