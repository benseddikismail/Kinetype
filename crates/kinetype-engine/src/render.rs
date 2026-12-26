//! Turns the scene description into frames. `Renderer::frame` is a pure function
//! of time, which is what lets every CPU core work on a different frame.
use crate::font::{self, Layout, Rect};
use crate::ir::*;
use crate::media::Source;
use crate::pen::{self, Pen};
use crate::raster::{self, blur, clear_rect, crop, mul255, IRect};
use crate::{background, emoji, post};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::*;

struct Rt {
    layer: Layer,
    by_unit: [Vec<Track>; 4],
    /// Tracks of single characters or shards.
    solo: Vec<Vec<Track>>,
    texts: Vec<(f32, Arc<Layout>)>,
    shape: Option<(Arc<Path>, font::Rect, Vec<f32>)>,
    media: Option<Source>,
    fill_media: Option<Source>,
    bg: background::Cache,
    has_weight: bool,
    pieces: Vec<(Arc<Path>, Rect, Option<usize>)>,
    morph: Option<Morph>,
}

/// Signed distance fields of two texts on a common grid.
struct Morph {
    w: usize,
    h: usize,
    ox: f32,
    oy: f32,
    /// Grid cells per unit.
    s: f32,
    a: Vec<f32>,
    b: Vec<f32>,
}

struct ShotRt {
    start: f32,
    end: f32,
    layers: Vec<Rt>,
    camera: Vec<Track>,
}

pub struct Renderer {
    pub scene: Scene,
    shots: Vec<ShotRt>,
    /// Device pixels per design unit.
    px: f32,
    post: post::Cache,
}

/// Accumulated properties of one unit (whole object, line, word or char).
#[derive(Clone, Copy)]
struct Lv {
    tx: f32,
    ty: f32,
    sx: f32,
    sy: f32,
    rot: f32,
    rx: f32,
    ry: f32,
    skew: f32,
    op: f32,
    blur: f32,
    weight: Option<f32>,
    write: Option<f32>,
    scramble: Option<f32>,
    trim: f32,
    trim0: f32,
    fill: f32,
    tracking: f32,
    chroma: f32,
    glow: f32,
    dust: f32,
    goo: f32,
    morph: f32,
    anchor: [f32; 2],
}
const ID: Lv = Lv {
    tx: 0.0,
    ty: 0.0,
    sx: 1.0,
    sy: 1.0,
    rot: 0.0,
    rx: 0.0,
    ry: 0.0,
    skew: 0.0,
    op: 1.0,
    blur: 0.0,
    weight: None,
    write: None,
    scramble: None,
    trim: 1.0,
    trim0: 0.0,
    fill: 1.0,
    tracking: 0.0,
    chroma: 0.0,
    glow: 1.0,
    dust: 0.0,
    goo: 0.0,
    morph: 0.0,
    anchor: [0.5, 0.5],
};

fn eval(tracks: &[Track], i: usize, t: f32, eases: &[Vec<f32>], color: &mut Option<(Rgba, f32)>, base: Rgba) -> Lv {
    apply(ID, tracks, i, t, eases, color, base)
}

fn apply(mut l: Lv, tracks: &[Track], i: usize, t: f32, eases: &[Vec<f32>], color: &mut Option<(Rgba, f32)>, base: Rgba) -> Lv {
    for tr in tracks {
        let Some(v) = tr.value(i, t, eases) else { continue };
        if let Some(a) = tr.anchor {
            // An idle track must not move the pivot of whatever is running now.
            let idle = if matches!(tr.p, Prop::Scale | Prop::ScaleX | Prop::ScaleY) { v == 1.0 } else { v == 0.0 };
            if !idle {
                l.anchor = a;
            }
        }
        match tr.p {
            Prop::X => l.tx += v,
            Prop::Y => l.ty += v,
            Prop::Scale => {
                l.sx *= v;
                l.sy *= v
            }
            Prop::ScaleX => l.sx *= v,
            Prop::ScaleY => l.sy *= v,
            Prop::Rot => l.rot += v,
            Prop::RotX => l.rx += v,
            Prop::RotY => l.ry += v,
            Prop::Skew => l.skew += v,
            Prop::Opacity => l.op *= v.clamp(0.0, 1.0),
            Prop::Blur => l.blur += v,
            Prop::Weight => l.weight = Some(v),
            Prop::Write => l.write = Some(l.write.map_or(v, |w| w.min(v))),
            Prop::Scramble => l.scramble = Some(v),
            Prop::Trim => l.trim = l.trim.min(v),
            Prop::TrimStart => l.trim0 = l.trim0.max(v),
            Prop::Fill => l.fill *= v,
            Prop::Tracking => l.tracking += v,
            Prop::Chroma => l.chroma += v,
            Prop::Glow => l.glow *= v,
            Prop::Dust => l.dust = l.dust.max(v),
            Prop::Goo => l.goo += v,
            Prop::Morph => l.morph = v,
            Prop::Color => {
                if v > 0.0 {
                    let cur = color.map(|c| c.0).unwrap_or(tr.from.unwrap_or(base));
                    let to = tr.to.unwrap_or(base);
                    let m = v.min(1.0);
                    *color = Some((lerp4(cur, to, m), 1.0));
                }
            }
        }
    }
    l
}

fn lerp4(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

impl Lv {
    fn is_3d(&self) -> bool {
        self.rx.abs() > 0.01 || self.ry.abs() > 0.01
    }
    fn matrix(&self, r: Rect) -> Transform {
        if self.tx == 0.0 && self.ty == 0.0 && self.sx == 1.0 && self.sy == 1.0 && self.rot == 0.0 && self.skew == 0.0 {
            return Transform::identity();
        }
        let (px, py) = r.at(self.anchor);
        let mut m = Transform::from_translate(-px, -py).post_concat(Transform::from_scale(self.sx, self.sy));
        if self.skew != 0.0 {
            m = m.post_concat(Transform::from_skew(-self.skew.to_radians().tan(), 0.0));
        }
        if self.rot != 0.0 {
            m = m.post_concat(Transform::from_rotate(self.rot));
        }
        m.post_translate(px + self.tx, py + self.ty)
    }
    /// Perspective map used when the unit is rotated in 3-D.
    fn map3(&self, r: Rect, p: Point) -> Point {
        const FOCAL: f32 = 1100.0;
        let (px, py) = r.at(self.anchor);
        let (x, y) = ((p.x - px) * self.sx, (p.y - py) * self.sy);
        let (sy, cy) = self.ry.to_radians().sin_cos();
        let (sx, cx) = self.rx.to_radians().sin_cos();
        let (x1, z1) = (x * cy, x * sy);
        let (y1, z2) = (y * cx - z1 * sx, y * sx + z1 * cx);
        let k = FOCAL / (FOCAL + z2).max(60.0);
        let (x2, y2) = (x1 * k, y1 * k);
        let (s, c) = self.rot.to_radians().sin_cos();
        Point::from_xy(x2 * c - y2 * s + px + self.tx, x2 * s + y2 * c + py + self.ty)
    }
}

fn map_path(p: &Path, f: impl Fn(Point) -> Point) -> Option<Path> {
    let mut b = PathBuilder::new();
    for s in p.segments() {
        match s {
            PathSegment::MoveTo(a) => {
                let a = f(a);
                b.move_to(a.x, a.y)
            }
            PathSegment::LineTo(a) => {
                let a = f(a);
                b.line_to(a.x, a.y)
            }
            PathSegment::QuadTo(a, c) => {
                let (a, c) = (f(a), f(c));
                b.quad_to(a.x, a.y, c.x, c.y)
            }
            PathSegment::CubicTo(a, c, d) => {
                let (a, c, d) = (f(a), f(c), f(d));
                b.cubic_to(a.x, a.y, c.x, c.y, d.x, d.y)
            }
            PathSegment::Close => b.close(),
        }
    }
    b.finish()
}

/// Something ready to be drawn: a glyph or a shape.
struct Item {
    outline: Option<Arc<font::Outline>>,
    owned: Option<Arc<Path>>,
    m: Transform,
    /// Placement inside the text block, to keep gradients continuous across glyphs.
    place: Transform,
    color: Option<Rgba>,
    op: f32,
    blur: f32,
    write: Option<(Arc<Pen>, f32)>,
    trim: (f32, f32),
    fill: f32,
    chroma: f32,
    line: usize,
    /// Emoji shown inside this path, and its placement in the text.
    art: Option<(Arc<font::Outline>, Transform)>,
}
impl Item {
    fn path(&self) -> Option<&Path> {
        self.owned.as_deref().or(self.outline.as_ref().and_then(|o| o.path.as_ref()))
    }
    fn bounds(&self) -> Option<tiny_skia::Rect> {
        self.path()?.bounds().transform(self.m)
    }
}

thread_local! {
    static POOL: RefCell<Vec<Pixmap>> = const { RefCell::new(vec![]) };
    static ACC: RefCell<Vec<u16>> = const { RefCell::new(vec![]) };
}
/// Take a cleared full-frame scratch buffer.
fn take(w: u32, h: u32) -> Pixmap {
    POOL.with(|p| {
        let mut p = p.borrow_mut();
        match p.iter().position(|q| q.width() == w && q.height() == h) {
            Some(i) => p.swap_remove(i),
            None => Pixmap::new(w, h).unwrap(),
        }
    })
}
/// Return a scratch buffer; `dirty` is the only part that was drawn on.
fn give(mut m: Pixmap, dirty: IRect) {
    clear_rect(&mut m, dirty);
    POOL.with(|p| {
        let mut p = p.borrow_mut();
        if p.len() < 6 {
            p.push(m)
        }
    });
}

/// Composite `src` onto `dst` at integer offset.
fn over(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, alpha: f32, mode: BlendMode, region: Option<IRect>) {
    if alpha <= 0.002 {
        return;
    }
    if mode != BlendMode::SourceOver && mode != BlendMode::Plus {
        let paint = PixmapPaint { opacity: alpha.min(1.0), blend_mode: mode, quality: FilterQuality::Nearest };
        dst.draw_pixmap(x, y, src.as_ref(), &paint, Transform::identity(), None);
        return;
    }
    let mut r = IRect { x0: x, y0: y, x1: x + src.width() as i32, y1: y + src.height() as i32 }.clip(dst.width(), dst.height());
    if let Some(q) = region {
        r = IRect { x0: r.x0.max(q.x0), y0: r.y0.max(q.y0), x1: r.x1.min(q.x1), y1: r.y1.min(q.y1) };
    }
    if r.is_empty() {
        return;
    }
    let k = (alpha.min(4.0) * 255.0) as u32;
    let (dw, sw) = (dst.width() as usize * 4, src.width() as usize * 4);
    let n = r.w() * 4;
    let plus = mode == BlendMode::Plus;
    for yy in r.y0..r.y1 {
        let d0 = yy as usize * dw + r.x0 as usize * 4;
        let s0 = (yy - y) as usize * sw + (r.x0 - x) as usize * 4;
        let s = &src.data()[s0..s0 + n];
        let d = &mut dst.data_mut()[d0..d0 + n];
        for (q, p) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
            if p[3] == 0 && p[0] == 0 && p[1] == 0 && p[2] == 0 {
                continue;
            }
            if plus {
                for i in 0..4 {
                    q[i] = (q[i] as u32 + (p[i] as u32 * k / 255)).min(255) as u8;
                }
            } else if k == 255 && p[3] == 255 {
                q.copy_from_slice(p);
            } else {
                let ia = 255 - mul255(p[3] as u32, k.min(255));
                for i in 0..4 {
                    q[i] = (mul255(p[i] as u32, k.min(255)) + mul255(q[i] as u32, ia)).min(255) as u8;
                }
            }
        }
    }
}

fn color(c: Rgba, op: f32) -> Color {
    let q = |v: f32| v.clamp(0.0, 1.0);
    Color::from_rgba(q(c[0]), q(c[1]), q(c[2]), q(c[3] * op)).unwrap()
}

fn blend(s: &str) -> BlendMode {
    match s {
        "add" => BlendMode::Plus,
        "screen" => BlendMode::Screen,
        "multiply" => BlendMode::Multiply,
        "difference" => BlendMode::Difference,
        "overlay" => BlendMode::Overlay,
        "exclusion" => BlendMode::Exclusion,
        _ => BlendMode::SourceOver,
    }
}

fn contour_lengths(p: &Path) -> Vec<f32> {
    let (mut out, mut cur, mut last, mut start) = (vec![], 0.0f32, Point::zero(), Point::zero());
    let d = |a: Point, b: Point| (a.x - b.x).hypot(a.y - b.y);
    let mut any = false;
    for s in p.segments() {
        match s {
            PathSegment::MoveTo(a) => {
                if any {
                    out.push(cur)
                }
                cur = 0.0;
                start = a;
                last = a;
                any = true;
            }
            PathSegment::LineTo(a) => {
                cur += d(last, a);
                last = a
            }
            PathSegment::QuadTo(c, e) => {
                let o = last;
                for i in 1..=12 {
                    let t = i as f32 / 12.0;
                    let q = Point::from_xy(
                        (1.0 - t).powi(2) * o.x + 2.0 * t * (1.0 - t) * c.x + t * t * e.x,
                        (1.0 - t).powi(2) * o.y + 2.0 * t * (1.0 - t) * c.y + t * t * e.y,
                    );
                    cur += d(last, q);
                    last = q;
                }
            }
            PathSegment::CubicTo(a, b, e) => {
                let o = last;
                for i in 1..=16 {
                    let t = i as f32 / 16.0;
                    let u = 1.0 - t;
                    let f = |p: f32, q: f32, r: f32, s: f32| {
                        u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
                    };
                    let q = Point::from_xy(f(o.x, a.x, b.x, e.x), f(o.y, a.y, b.y, e.y));
                    cur += d(last, q);
                    last = q;
                }
            }
            PathSegment::Close => {
                cur += d(last, start);
                last = start
            }
        }
    }
    if any {
        out.push(cur)
    }
    out
}

/// Split into contours so each can be trimmed by its own length.
fn contours(p: &Path) -> Vec<Path> {
    let mut out = vec![];
    let mut b = PathBuilder::new();
    for s in p.segments() {
        match s {
            PathSegment::MoveTo(a) => {
                if let Some(q) = std::mem::replace(&mut b, PathBuilder::new()).finish() {
                    out.push(q)
                }
                b.move_to(a.x, a.y)
            }
            PathSegment::LineTo(a) => b.line_to(a.x, a.y),
            PathSegment::QuadTo(a, c) => b.quad_to(a.x, a.y, c.x, c.y),
            PathSegment::CubicTo(a, c, d) => b.cubic_to(a.x, a.y, c.x, c.y, d.x, d.y),
            PathSegment::Close => b.close(),
        }
    }
    if let Some(q) = b.finish() {
        out.push(q)
    }
    out
}

impl Renderer {
    pub fn new(scene: Scene) -> Result<Renderer, String> {
        let px = scene.w.min(scene.h) as f32 / 1080.0;
        let mut shots = vec![];
        for s in &scene.shots {
            let mut layers = vec![];
            for l in &s.layers {
                layers.push(Rt::new(l.clone(), px, scene.fps)?);
            }
            shots.push(ShotRt { start: s.start, end: s.end, layers, camera: s.camera.clone() });
        }
        Ok(Renderer { scene, shots, px, post: Default::default() })
    }

    pub fn frames(&self) -> usize {
        ((self.scene.duration * self.scene.fps).round() as usize).max(1)
    }

    pub fn frame(&self, i: usize) -> Result<Pixmap, String> {
        // Sampling slightly after the frame boundary makes events that are placed
        // exactly on a boundary land on that frame despite float rounding.
        let t = i as f32 / self.scene.fps + 1e-4;
        let mut out = None;
        for (k, tr) in self.scene.transitions.iter().enumerate() {
            if t >= tr.t && t < tr.t + tr.d && k + 1 < self.shots.len() {
                let q = (t - tr.t) / tr.d;
                let e = &self.scene.eases;
                let p = ease(e.get(tr.ease), q);
                let v = (ease(e.get(tr.ease), (q + 0.02).min(1.0)) - ease(e.get(tr.ease), (q - 0.02).max(0.0))) / 0.04;
                let a = self.shot(k, t)?;
                let b = self.shot(k + 1, t)?;
                out = Some(post::transition(tr, a, b, p, v.abs(), t, self.px));
                break;
            }
        }
        let mut out = match out {
            Some(o) => o,
            None => {
                let k = self.shots.iter().rposition(|s| t >= s.start - 1e-4).unwrap_or(0);
                self.shot(k, t)?
            }
        };
        post::apply(&mut out, &self.scene.post, t, i as u32, self.px, &self.post);
        Ok(out)
    }

    fn camera(&self, s: &ShotRt, t: f32) -> Lv {
        let mut c = eval(&s.camera, 0, t, &self.scene.eases, &mut None, [1.0; 4]);
        for f in &self.scene.post {
            let Some(p) = post::phase(f, t) else { continue };
            let k = f.amount * if f.d.is_some() { (1.0 - p).powi(2) } else { 1.0 };
            match f.kind.as_str() {
                "shake" => {
                    let q = t * if f.freq > 0.0 { f.freq } else { 22.0 };
                    c.tx += noise1(q, 1) * 34.0 * k;
                    c.ty += noise1(q, 2) * 34.0 * k;
                    c.rot += noise1(q, 3) * 1.1 * k;
                }
                "punch" => {
                    c.sx *= 1.0 + 0.09 * k;
                    c.sy *= 1.0 + 0.09 * k;
                }
                _ => {}
            }
        }
        c
    }

    fn shot(&self, k: usize, t: f32) -> Result<Pixmap, String> {
        let (w, h) = (self.scene.w, self.scene.h);
        let mut out = Pixmap::new(w, h).unwrap();
        let s = &self.shots[k];
        for l in &s.layers {
            if t < l.layer.start - 1e-4 || t >= l.layer.end - 1e-4 {
                continue;
            }
            self.layer(&mut out, l, s, t)?;
        }
        let _ = s.end;
        Ok(out)
    }

    /// Design space to device pixels, including the camera scaled by parallax.
    fn view(&self, s: &ShotRt, par: f32, t: f32) -> Transform {
        let base = Transform::from_scale(self.px, self.px).post_translate(self.scene.w as f32 / 2.0, self.scene.h as f32 / 2.0);
        if par == 0.0 {
            return base;
        }
        let c = self.camera(s, t);
        Transform::from_translate(c.tx * par, c.ty * par)
            .post_concat(Transform::from_rotate(c.rot * par))
            .post_concat(Transform::from_scale(c.sx.max(0.001).powf(par), c.sy.max(0.001).powf(par)))
            .post_concat(base)
    }

    fn layer(&self, out: &mut Pixmap, l: &Rt, s: &ShotRt, t: f32) -> Result<(), String> {
        let ly = &l.layer;
        let eases = &self.scene.eases;
        match &ly.kind {
            Kind::Bg(b) => {
                let lv = eval(&l.by_unit[0], 0, t, eases, &mut None, [1.0; 4]);
                let op = ly.opacity * lv.op;
                let c = self.camera(s, t);
                let v = background::View { px: self.px, cam: (c.tx * self.px, c.ty * self.px) };
                if op >= 0.999 {
                    background::draw(out, b, t - ly.start, &l.bg, &v);
                } else if op > 0.0 {
                    let mut tmp = Pixmap::new(out.width(), out.height()).unwrap();
                    background::draw(&mut tmp, b, t - ly.start, &l.bg, &v);
                    over(out, &tmp, 0, 0, op, blend(&ly.blend), None);
                }
            }
            Kind::Media(m) => {
                let lv = eval(&l.by_unit[0], 0, t, eases, &mut None, [1.0; 4]);
                let op = ly.opacity * lv.op;
                if op <= 0.002 {
                    return Ok(());
                }
                let mut frame = l.media.as_ref().unwrap().frame(t - ly.start)?;
                if lv.blur > 0.3 {
                    let mut f = (*frame).clone();
                    blur(&mut f, lv.blur * self.px);
                    frame = Arc::new(f);
                }
                let r = Rect { x0: -m.w / 2.0, y0: -m.h / 2.0, x1: m.w / 2.0, y1: m.h / 2.0 };
                let to_units =
                    Transform::from_scale(m.w / frame.width() as f32, m.h / frame.height() as f32).post_translate(r.x0, r.y0);
                let ts = to_units.post_concat(lv.matrix(r)).post_concat(place(ly)).post_concat(self.view(s, ly.parallax, t));
                let mode = blend(&ly.blend);
                let snap = (ts.sx - 1.0).abs() < 1e-3
                    && (ts.sy - 1.0).abs() < 1e-3
                    && ts.kx.abs() < 1e-5
                    && ts.ky.abs() < 1e-5
                    && (ts.tx - ts.tx.round()).abs() < 0.05
                    && (ts.ty - ts.ty.round()).abs() < 0.05;
                if snap {
                    over(out, &frame, ts.tx.round() as i32, ts.ty.round() as i32, op, mode, None);
                } else {
                    let p = PixmapPaint { opacity: op.min(1.0), blend_mode: mode, quality: FilterQuality::Bilinear };
                    out.draw_pixmap(0, 0, (*frame).as_ref(), &p, ts, None);
                }
            }
            Kind::Morph { from, to, .. } => self.morph(out, l, s, t, *from, *to),
            _ => self.vector(out, l, s, t)?,
        }
        Ok(())
    }

    fn vector(&self, out: &mut Pixmap, l: &Rt, s: &ShotRt, t: f32) -> Result<(), String> {
        let ly = &l.layer;
        let st = &ly.style;
        let (w, h) = (out.width(), out.height());
        let now = self.items(l, s, t);
        if now.is_empty() {
            return Ok(());
        }
        let obj = eval(&l.by_unit[0], 0, t, &self.scene.eases, &mut None, [1.0; 4]);

        // How far does anything travel while the shutter is open?
        let sh = self.scene.shutter / self.scene.fps;
        let mut k = 1usize;
        if sh > 0.0 && self.scene.blur_samples > 1 {
            let next = self.items(l, s, t + sh);
            let mut d = 0.0f32;
            if next.len() == now.len() {
                for (a, b) in now.iter().zip(&next) {
                    if a.op.max(b.op) < 0.01
                        || a.outline.as_ref().map(Arc::as_ptr) != b.outline.as_ref().map(Arc::as_ptr) && !l.has_weight
                    {
                        continue;
                    }
                    let (p, q) = if a.owned.is_none() || a.write.is_some() {
                        let Some(bb) = a.path().map(|p| p.bounds()) else { continue };
                        let mut p = [
                            Point::from_xy(bb.left(), bb.top()),
                            Point::from_xy(bb.right(), bb.bottom()),
                            Point::from_xy(bb.left(), bb.bottom()),
                            Point::from_xy(bb.right(), bb.top()),
                        ];
                        let mut q = p;
                        a.m.map_points(&mut p);
                        b.m.map_points(&mut q);
                        (p, q)
                    } else {
                        let (Some(x), Some(y)) = (a.bounds(), b.bounds()) else { continue };
                        let c = |r: tiny_skia::Rect| {
                            [
                                Point::from_xy(r.left(), r.top()),
                                Point::from_xy(r.right(), r.bottom()),
                                Point::from_xy(r.left(), r.bottom()),
                                Point::from_xy(r.right(), r.top()),
                            ]
                        };
                        (c(x), c(y))
                    };
                    for i in 0..4 {
                        d = d.max((p[i].x - q[i].x).hypot(p[i].y - q[i].y));
                    }
                }
            }
            if d > 1.2 {
                k = ((d / 1.8).ceil() as usize).clamp(2, self.scene.blur_samples as usize);
            }
        }

        let mask = self.clip_mask(l, s, t, w, h);
        let mode = blend(&ly.blend);
        let direct = k == 1
            && mask.is_none()
            && mode == BlendMode::SourceOver
            && st.shadow.is_none()
            && st.glow.is_none()
            && st.echo.is_none()
            && l.fill_media.is_none()
            && obj.dust <= 0.0
            && obj.goo <= 0.0;
        if direct {
            for it in &now {
                self.item(out, it, l);
            }
            return Ok(());
        }

        let mut buf = take(w, h);
        let mut dirty = IRect::EMPTY;
        if let Some(e) = &st.echo {
            for i in (1..=e.count).rev() {
                let mut items = self.items(l, s, t - i as f32 * e.dt);
                for it in &mut items {
                    it.op *= e.decay.powi(i as i32);
                    dirty = dirty.join(self.item(&mut buf, it, l));
                }
            }
        }
        if k == 1 {
            for it in &now {
                dirty = dirty.join(self.item(&mut buf, it, l));
            }
        } else {
            dirty = dirty.join(self.smear(&mut buf, l, s, t, sh, k));
        }
        dirty = dirty.clip(w, h);
        if let Some(m) = &mask {
            buf.apply_mask(m);
        }
        if let (Some(src), Some(Fill::Media { media })) = (&l.fill_media, &st.fill) {
            // Video or photo inside the letters.
            let f = src.frame(t - ly.start)?;
            let v = self.view(s, ly.parallax, t);
            let (ox, oy) = (v.tx + (ly.pos[0] - media.w / 2.0) * self.px, v.ty + (ly.pos[1] - media.h / 2.0) * self.px);
            let kx = f.width() as f32 / (media.w * self.px);
            for y in dirty.y0..dirty.y1 {
                for x in dirty.x0..dirty.x1 {
                    let i = (y as usize * w as usize + x as usize) * 4;
                    let a = buf.data()[i + 3] as f32 / 255.0;
                    if a > 0.0 {
                        let c = raster::sample(&f, (x as f32 + 0.5 - ox) * kx, (y as f32 + 0.5 - oy) * kx);
                        for j in 0..3 {
                            buf.data_mut()[i + j] = (c[j] * a) as u8;
                        }
                    }
                }
            }
        }
        if obj.goo > 0.05 && !dirty.is_empty() {
            dirty = goo(&mut buf, dirty, obj.goo * self.px);
        }
        if obj.dust > 0.0 && !dirty.is_empty() {
            let mut b2 = take(w, h);
            let d2 = dust(&mut b2, &buf, dirty, obj.dust, &st.dust, self.px);
            give(std::mem::replace(&mut buf, b2), dirty.grow(2));
            dirty = d2;
        }
        if !dirty.is_empty() {
            if let Some(g) = &st.glow {
                let r = g.radius * self.px;
                let k = g.strength * obj.glow;
                if k > 0.01 {
                    let area = dirty.grow((r * 3.0) as i32 + 2);
                    let area = IRect {
                        x0: area.x0.max(-(r * 3.0) as i32),
                        y0: area.y0.max(-(r * 3.0) as i32),
                        x1: area.x1.min(w as i32 + (r * 3.0) as i32),
                        y1: area.y1.min(h as i32 + (r * 3.0) as i32),
                    };
                    // A tight halo plus a wide one looks like light, not like fuzz.
                    for (rad, a) in [(r * 0.28, 0.75), (r, 0.9)] {
                        let mut c = crop(&buf, area);
                        if let Some(col) = g.color {
                            recolor(&mut c, col);
                        }
                        blur(&mut c, rad);
                        over(out, &c, area.x0, area.y0, k * a, BlendMode::Plus, None);
                    }
                }
            }
            if let Some(sd) = &st.shadow {
                let r = sd.blur * self.px;
                let area = dirty.grow((r * 3.0) as i32 + 2);
                let mut c = crop(&buf, area);
                recolor(&mut c, sd.color);
                blur(&mut c, r);
                over(
                    out,
                    &c,
                    area.x0 + (sd.dx * self.px) as i32,
                    area.y0 + (sd.dy * self.px) as i32,
                    1.0,
                    BlendMode::SourceOver,
                    None,
                );
            }
            over(out, &buf, 0, 0, 1.0, mode, Some(dirty));
        }
        give(buf, dirty.grow(2));
        Ok(())
    }

    /// One text turning into another: blend their distance fields.
    fn morph(&self, out: &mut Pixmap, l: &Rt, s: &ShotRt, t: f32, from: Rgba, to: Rgba) {
        let Some(m) = &l.morph else { return };
        let obj = eval(&l.by_unit[0], 0, t, &self.scene.eases, &mut None, [1.0; 4]);
        let p = obj.morph.clamp(0.0, 1.0);
        let r = Rect { x0: m.ox, y0: m.oy, x1: m.ox + m.w as f32 / m.s, y1: m.oy + m.h as f32 / m.s };
        let ts = obj.matrix(r).post_concat(place(&l.layer)).post_concat(self.view(s, l.layer.parallax, t));
        let Some(inv) = ts.invert() else { return };
        let Some(b) = tiny_skia::Rect::from_ltrb(r.x0, r.y0, r.x1, r.y1).and_then(|b| b.transform(ts)) else { return };
        let area = IRect::from_f(b.left(), b.top(), b.right(), b.bottom(), 1.0).clip(out.width(), out.height());
        let c = lerp4(from, to, p);
        let op = obj.op * l.layer.opacity * c[3];
        // Slight swelling half way keeps thin strokes connected while they travel.
        let swell = 7.0 * (std::f32::consts::PI * p).sin() * m.s;
        let k = ts.sx.hypot(ts.ky) / m.s;
        let w = out.width() as usize;
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let mut q = [Point::from_xy(x as f32 + 0.5, y as f32 + 0.5)];
                inv.map_points(&mut q);
                let (gx, gy) = ((q[0].x - m.ox) * m.s - 0.5, (q[0].y - m.oy) * m.s - 0.5);
                if gx < 0.0 || gy < 0.0 || gx >= (m.w - 1) as f32 || gy >= (m.h - 1) as f32 {
                    continue;
                }
                let (i, j) = (gx as usize, gy as usize);
                let (u, v) = (gx - i as f32, gy - j as f32);
                let n = j * m.w + i;
                let at =
                    |f: &[f32]| (f[n] * (1.0 - u) + f[n + 1] * u) * (1.0 - v) + (f[n + m.w] * (1.0 - u) + f[n + m.w + 1] * u) * v;
                let d = at(&m.a) * (1.0 - p) + at(&m.b) * p - swell;
                let a = (0.5 - d * k).clamp(0.0, 1.0) * op;
                if a > 0.002 {
                    let o = (y as usize * w + x as usize) * 4;
                    let e = &mut out.data_mut()[o..o + 4];
                    for z in 0..3 {
                        e[z] = (c[z] * 255.0 * a + e[z] as f32 * (1.0 - a) + 0.5) as u8;
                    }
                    e[3] = (255.0 * a + e[3] as f32 * (1.0 - a) + 0.5).min(255.0) as u8;
                }
            }
        }
    }

    /// What is visible at `t`, for automatic checks: layer, text and box in units.
    pub fn inspect(&self, i: usize) -> Vec<(usize, String, [f32; 4], f32, Rgba)> {
        let t = i as f32 / self.scene.fps + 1e-4;
        let k = self.shots.iter().rposition(|s| t >= s.start - 1e-4).unwrap_or(0);
        let s = &self.shots[k];
        let mut out = vec![];
        for (n, l) in s.layers.iter().enumerate() {
            if t < l.layer.start - 1e-4 || t >= l.layer.end - 1e-4 || !matches!(l.layer.kind, Kind::Text(_)) {
                continue;
            }
            let mut r = IRect::EMPTY;
            let (mut op, mut m) = (0.0f32, 0);
            let mut col = base_color(&l.layer.style);
            for it in self.items(l, s, t) {
                if it.op > 0.02 && it.write.as_ref().is_none_or(|w| w.1 > 0.5) {
                    if let Some(b) = it.bounds() {
                        r = r.join(IRect::from_f(b.left(), b.top(), b.right(), b.bottom(), 0.0));
                        op += it.op;
                        m += 1;
                        col = it.color.unwrap_or(col);
                    }
                }
            }
            if m > 0 {
                let f = |v: i32, half: u32| (v as f32 - half as f32 / 2.0) / self.px;
                let (w, h) = (self.scene.w, self.scene.h);
                let text = l.text_at(t).map(|x| x.word_text.join(" ")).unwrap_or_default();
                out.push((k * 1000 + n, text, [f(r.x0, w), f(r.y0, h), f(r.x1, w), f(r.y1, h)], op / m as f32, col));
            }
        }
        out
    }

    /// Motion blur: average `k` renders spread over the open shutter.
    fn smear(&self, buf: &mut Pixmap, l: &Rt, s: &ShotRt, t: f32, sh: f32, k: usize) -> IRect {
        let (w, h) = (buf.width(), buf.height());
        ACC.with(|acc| {
            let mut acc = acc.borrow_mut();
            let n = (w * h * 4) as usize;
            if acc.len() < n {
                acc.clear();
                acc.resize(n, 0);
            }
            let mut tmp = take(w, h);
            let mut all = IRect::EMPTY;
            let ww = w as usize * 4;
            for j in 0..k {
                let tj = t + sh * (j as f32 + 0.5) / k as f32;
                let mut r = IRect::EMPTY;
                for it in &self.items(l, s, tj) {
                    r = r.join(self.item(&mut tmp, it, l));
                }
                let r = r.clip(w, h);
                if r.is_empty() {
                    continue;
                }
                all = all.join(r);
                for y in r.y0 as usize..r.y1 as usize {
                    let (a, b) = (y * ww + r.x0 as usize * 4, y * ww + r.x1 as usize * 4);
                    for (q, p) in acc[a..b].iter_mut().zip(&tmp.data()[a..b]) {
                        *q += *p as u16;
                    }
                }
                clear_rect(&mut tmp, r);
            }
            give(tmp, IRect::EMPTY);
            if all.is_empty() {
                return all;
            }
            let m = 65536 / k as u32;
            for y in all.y0 as usize..all.y1 as usize {
                let (a, b) = (y * ww + all.x0 as usize * 4, y * ww + all.x1 as usize * 4);
                for (q, p) in buf.data_mut()[a..b].chunks_exact_mut(4).zip(acc[a..b].chunks_exact_mut(4)) {
                    let c = [0, 1, 2, 3].map(|i| ((p[i] as u32 * m + 32768) >> 16).min(255));
                    if c[3] > 0 {
                        let ia = 255 - c[3];
                        for i in 0..4 {
                            q[i] = (c[i] + mul255(q[i] as u32, ia)).min(255) as u8;
                        }
                    }
                    p.fill(0);
                }
            }
            all
        })
    }

    /// Clip region for masked line reveals.
    fn clip_mask(&self, l: &Rt, s: &ShotRt, t: f32, w: u32, h: u32) -> Option<Mask> {
        if !l.layer.clips.iter().any(|c| t >= c[0] && t < c[1]) {
            return None;
        }
        let lay = l.text_at(t)?;
        let obj = eval(&l.by_unit[0], 0, t, &self.scene.eases, &mut None, [1.0; 4]);
        let ts = obj.matrix(lay.bbox).post_concat(place(&l.layer)).post_concat(self.view(s, l.layer.parallax, t));
        let mut m = Mask::new(w, h)?;
        for r in &lay.lines {
            let pad = (r.y1 - r.y0) * 0.12;
            let side = (r.y1 - r.y0) * 0.4;
            let q = tiny_skia::Rect::from_ltrb(r.x0 - side, r.y0 - pad - lay.asc * 0.12, r.x1 + side, r.y1 + lay.desc.max(pad))?;
            m.fill_path(&PathBuilder::from_rect(q), FillRule::Winding, true, ts);
        }
        Some(m)
    }

    fn items(&self, l: &Rt, s: &ShotRt, t: f32) -> Vec<Item> {
        // Discrete changes are held for the whole frame, so they never smear.
        let t0 = (t * self.scene.fps + 1e-3).floor() / self.scene.fps;
        let ly = &l.layer;
        let eases = &self.scene.eases;
        let base = base_color(&ly.style);
        let view = place(ly).post_concat(self.view(s, ly.parallax, t));
        let mut col0 = None;
        let obj = eval(&l.by_unit[0], 0, t, eases, &mut col0, base);
        if obj.op * ly.opacity <= 0.002 {
            return vec![];
        }
        if let Some((p, r, _)) = &l.shape {
            let m = obj.matrix(*r);
            let (owned, m) = if obj.is_3d() {
                let full = view;
                let q = map_path(p, |p| {
                    let mut a = [obj.map3(*r, p)];
                    full.map_points(&mut a);
                    a[0]
                });
                (q.map(Arc::new), Transform::identity())
            } else {
                (Some(p.clone()), m.post_concat(view))
            };
            return vec![Item {
                outline: None,
                owned,
                m,
                place: Transform::identity(),
                color: col0.map(|c| c.0),
                op: obj.op * ly.opacity,
                blur: obj.blur * self.px,
                write: None,
                trim: (obj.trim0, obj.trim),
                fill: obj.fill,
                chroma: obj.chroma * self.px,
                line: 0,
                art: None,
            }];
        }
        if !l.pieces.is_empty() {
            let om = obj.matrix(l.texts[0].1.bbox).post_concat(view);
            return l
                .pieces
                .iter()
                .enumerate()
                .map(|(i, (p, r, e))| {
                    let mut c = col0;
                    let lv = l.char_state(i, t, eases, &mut c, base);
                    Item {
                        outline: None,
                        owned: Some(p.clone()),
                        m: lv.matrix(*r).post_concat(om),
                        place: Transform::identity(),
                        color: c.map(|c| c.0),
                        op: lv.op * obj.op * ly.opacity,
                        blur: (lv.blur + obj.blur) * self.px,
                        write: None,
                        trim: (0.0, 1.0),
                        fill: 1.0,
                        chroma: 0.0,
                        line: 0,
                        art: e.map(|g| {
                            let g = &l.texts[0].1.glyphs[g];
                            (g.font.outline(g.gid, g.weight), g.base())
                        }),
                    }
                })
                .collect();
        }
        let Some(lay) = l.text_at(t0 + 1e-4) else { return vec![] };
        let lines: Vec<(Lv, Option<(Rgba, f32)>)> = (0..lay.lines.len())
            .map(|i| {
                let mut c = col0;
                (eval(&l.by_unit[1], i, t, eases, &mut c, base), c)
            })
            .collect();
        let words: Vec<(Lv, Option<(Rgba, f32)>, usize)> = (0..lay.words.len())
            .map(|i| {
                let li = lay.glyphs.iter().find(|g| g.word == i).map(|g| g.line).unwrap_or(0);
                let mut c = lines[li].1;
                (eval(&l.by_unit[2], i, t, eases, &mut c, base), c, li)
            })
            .collect();
        let chars: Vec<(Lv, Option<(Rgba, f32)>)> = {
            let mut word_of = vec![0; lay.chars.len()];
            for g in &lay.glyphs {
                word_of[g.ch] = g.word;
            }
            (0..lay.chars.len())
                .map(|i| {
                    let mut c = words[word_of[i]].1;
                    (l.char_state(i, t, eases, &mut c, base), c)
                })
                .collect()
        };

        // Animated weight and tracking move glyphs, so re-flow each line.
        let n = lay.glyphs.len();
        let mut wt = vec![0u16; n];
        let mut dx = vec![0f32; n];
        let mut adv = vec![0f32; n];
        for (i, g) in lay.glyphs.iter().enumerate() {
            let v = chars[g.ch].0.weight.or(words[g.word].0.weight).or(lines[g.line].0.weight).or(obj.weight);
            wt[i] = v.map(|v| g.font.clamp_weight(v)).unwrap_or(g.weight);
            adv[i] = g.adv;
        }
        if l.has_weight || obj.tracking != 0.0 {
            for li in 0..lay.lines.len() {
                let mut idx: Vec<usize> = (0..n).filter(|i| lay.glyphs[*i].line == li).collect();
                idx.sort_by(|a, b| lay.glyphs[*a].x.total_cmp(&lay.glyphs[*b].x));
                let mut shift = 0.0;
                for &i in &idx {
                    let g = &lay.glyphs[i];
                    dx[i] = shift;
                    if wt[i] != g.weight {
                        let k = g.size / font::EM;
                        adv[i] = g.adv + (g.font.outline(g.gid, wt[i]).adv - g.font.outline(g.gid, g.weight).adv) * k;
                    }
                    shift += adv[i] - g.adv + obj.tracking;
                }
                let total = shift - obj.tracking;
                for &i in &idx {
                    dx[i] -= total * lay.align;
                }
            }
        }

        let any3 = obj.is_3d()
            || lines.iter().any(|x| x.0.is_3d())
            || words.iter().any(|x| x.0.is_3d())
            || chars.iter().any(|x| x.0.is_3d());
        let mut out = Vec::with_capacity(n);
        for (i, g) in lay.glyphs.iter().enumerate() {
            let (c, col) = &chars[g.ch];
            let (wd, ln) = (&words[g.word].0, &lines[g.line].0);
            let op = c.op * wd.op * ln.op * obj.op * ly.opacity;
            let mut gid = g.gid;
            let mut base_x = g.x + dx[i];
            if let Some(v) = c.scramble.or(wd.scramble).or(obj.scramble).filter(|_| !g.font.is_color) {
                if v < 1.0 {
                    // Decode effect: random letters that settle on the real one.
                    const SET: &[u8] = b"ABCDEFGHJKLNPRSTUVXYZabcdeghknopqrsuvxyz0123456789#$%&?+=<>/!:|ijlt";
                    let seed = hash((t0 * 22.0) as u32 ^ (g.ch as u32).wrapping_mul(2654435761));
                    // Take the candidate that fits the slot best, so letters never collide.
                    let best = (0..7u32)
                        .filter_map(|j| g.font.glyph_for(SET[hash(seed ^ (j * 977)) as usize % SET.len()] as char))
                        .map(|q| (q, g.font.outline(q, wt[i]).adv * g.size / font::EM))
                        .min_by(|a, b| (a.1 - adv[i]).abs().total_cmp(&(b.1 - adv[i]).abs()));
                    if let Some((q, w)) = best {
                        gid = q;
                        base_x += (adv[i] - w) / 2.0;
                    }
                }
            }
            let outline = g.font.outline(gid, wt[i]);
            if outline.path.is_none() || op <= 0.002 {
                // Keep the slot so item lists line up between shutter samples.
                out.push(Item {
                    outline: None,
                    owned: None,
                    m: Transform::identity(),
                    place: Transform::identity(),
                    color: None,
                    op: 0.0,
                    blur: 0.0,
                    write: None,
                    trim: (0.0, 1.0),
                    fill: 1.0,
                    chroma: 0.0,
                    line: g.line,
                    art: None,
                });
                continue;
            }
            let k = g.size / font::EM;
            let place = Transform::from_row(k, 0.0, 0.0, k, base_x, g.y);
            let mv = |r: Rect| Rect { x0: r.x0 + dx[i], x1: r.x1 + dx[i], ..r };
            let cr = Rect { x1: lay.chars[g.ch].x1 + adv[i] - g.adv, ..mv(lay.chars[g.ch]) };
            let cr = Rect { x1: cr.x1 + if cr.x1 < cr.x0 { cr.x0 - cr.x1 } else { 0.0 }, ..cr };
            let wr = lay.words[g.word];
            let lr = lay.lines[g.line];
            let (mut owned, m);
            if any3 {
                owned = outline.path.as_ref().and_then(|p| {
                    map_path(p, |q| {
                        let mut a = [q];
                        place.map_points(&mut a);
                        for (lv, r) in [(c, cr), (wd, wr), (ln, lr), (&obj, lay.bbox)] {
                            if lv.is_3d() {
                                a[0] = lv.map3(r, a[0])
                            } else {
                                lv.matrix(r).map_points(&mut a)
                            }
                        }
                        view.map_points(&mut a);
                        a[0]
                    })
                });
                owned = owned.filter(|p| p.bounds().width() > 0.0 || p.bounds().height() > 0.0);
                m = Transform::identity();
                if owned.is_none() {
                    continue;
                }
            } else {
                owned = None;
                m = place
                    .post_concat(c.matrix(cr))
                    .post_concat(wd.matrix(wr))
                    .post_concat(ln.matrix(lr))
                    .post_concat(obj.matrix(lay.bbox))
                    .post_concat(view);
            }
            let wp = [c.write, wd.write, ln.write, obj.write]
                .into_iter()
                .flatten()
                .fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.min(b))));
            out.push(Item {
                outline: Some(outline),
                owned: owned.map(Arc::new),
                m,
                place,
                color: col.map(|c| c.0),
                op,
                blur: (c.blur + wd.blur + ln.blur + obj.blur) * self.px,
                write: wp.filter(|p| *p < 1.0).map(|p| (pen::get(&g.font, gid, wt[i]), p)),
                trim: (c.trim0.max(wd.trim0).max(obj.trim0), c.trim.min(wd.trim).min(obj.trim)),
                fill: c.fill * wd.fill * ln.fill * obj.fill,
                chroma: (c.chroma + wd.chroma + obj.chroma) * self.px,
                line: g.line,
                art: None,
            });
        }
        out
    }

    /// Draw one glyph or shape; returns the touched area.
    fn item(&self, out: &mut Pixmap, it: &Item, l: &Rt) -> IRect {
        let _ = it.line;
        let st = &l.layer.style;
        if it.op <= 0.002 || it.write.as_ref().is_some_and(|w| w.1 <= 0.0) {
            return IRect::EMPTY;
        }
        let (Some(b), Some(path)) = (it.bounds(), it.path()) else { return IRect::EMPTY };
        let sc = (it.m.sx.hypot(it.m.ky)).max(1e-6);
        // Stroke width is in design units; undo the glyph scale for unmapped paths.
        let unit = if it.owned.is_some() && it.outline.is_some() { self.px } else { it.place.sx.recip() };
        let sw = st.stroke.as_ref().map(|s| s.width).unwrap_or(0.0);
        let grow = sw * unit * if it.owned.is_some() && it.outline.is_some() { 1.0 } else { sc } + 2.0;
        let mut r = IRect::from_f(b.left(), b.top(), b.right(), b.bottom(), grow + it.blur * 3.0 + it.chroma);
        if let Some(e) = &st.extrude {
            let (dx, dy) = (e.dx * self.px, e.dy * self.px);
            r = r.join(IRect {
                x0: r.x0 + dx.min(0.0) as i32 - 1,
                y0: r.y0 + dy.min(0.0) as i32 - 1,
                x1: r.x1 + dx.max(0.0) as i32 + 1,
                y1: r.y1 + dy.max(0.0) as i32 + 1,
            });
        }
        let vis = r.clip(out.width(), out.height());
        if vis.is_empty() {
            return IRect::EMPTY;
        }
        let hollow = l.shape.is_none()
            && it.outline.as_ref().is_none_or(|o| o.color.is_none())
            && sw > 0.0
            && (it.fill < 0.999 || matches!(st.fill, Some(Fill::None)));
        let temp = it.blur > 0.3 || it.write.is_some() || it.chroma > 0.4 || hollow;
        if !temp {
            self.paint(out, it, path, l, it.m, unit, hollow, it.op);
            return vis;
        }
        let m = (it.blur * 3.0 + it.chroma) as i32 + 2;
        let area = vis.grow(m);
        let area = IRect { x0: area.x0.max(r.x0), y0: area.y0.max(r.y0), x1: area.x1.min(r.x1), y1: area.y1.min(r.y1) };
        let Some(mut tmp) = Pixmap::new(area.w().max(1) as u32, area.h().max(1) as u32) else { return IRect::EMPTY };
        self.paint(&mut tmp, it, path, l, it.m.post_translate(-area.x0 as f32, -area.y0 as f32), unit, hollow, 1.0);
        if let (Some((pen, p)), Some(inv)) = (&it.write, it.m.invert()) {
            if pen.w > 1 && it.owned.is_none() {
                let w = tmp.width() as usize;
                let soft = 0.018;
                let p = p * (1.0 + soft);
                for (i, q) in tmp.data_mut().chunks_exact_mut(4).enumerate() {
                    if q[3] == 0 {
                        continue;
                    }
                    let mut a = [Point::from_xy((i % w) as f32 + 0.5 + area.x0 as f32, (i / w) as f32 + 0.5 + area.y0 as f32)];
                    inv.map_points(&mut a);
                    let k = ((p - pen.at(a[0].x, a[0].y)) / soft).clamp(0.0, 1.0);
                    if k < 1.0 {
                        let k = (k * 255.0) as u32;
                        for c in q {
                            *c = mul255(*c as u32, k) as u8;
                        }
                    }
                }
            }
        }
        if it.blur > 0.3 {
            blur(&mut tmp, it.blur);
        }
        if it.chroma > 0.4 {
            post::chroma(&mut tmp, it.chroma.round() as i32);
        }
        over(out, &tmp, area.x0, area.y0, it.op, BlendMode::SourceOver, None);
        vis
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(&self, out: &mut Pixmap, it: &Item, path: &Path, l: &Rt, ts: Transform, unit: f32, hollow: bool, op: f32) {
        let st = &l.layer.style;
        if let Some(c) = it.outline.as_ref().and_then(|o| o.color.as_ref()) {
            let op = op * it.fill;
            if op <= 0.002 {
                return;
            }
            let a = c.area;
            if it.owned.is_some() {
                let mut q = [Point::zero(); 4];
                let pts = path.segments().filter_map(|s| match s {
                    PathSegment::MoveTo(p) | PathSegment::LineTo(p) => Some(p),
                    _ => None,
                });
                q.iter_mut().zip(pts).for_each(|(q, p)| *q = p);
                ts.map_points(&mut q);
                let size = (q[0].x - q[1].x).hypot(q[0].y - q[1].y).max((q[0].x - q[3].x).hypot(q[0].y - q[3].y));
                emoji::quad(out, c.image(size), q, op);
            } else {
                let size = a.width().max(a.height()) * ts.sx.hypot(ts.ky).max(ts.kx.hypot(ts.sy));
                let img = c.image(size);
                let m = Transform::from_scale(a.width() / img.width() as f32, a.height() / img.height() as f32)
                    .post_translate(a.left(), a.top())
                    .post_concat(ts);
                let p = PixmapPaint { opacity: op.min(1.0), quality: FilterQuality::Bilinear, ..Default::default() };
                out.draw_pixmap(0, 0, img.as_ref(), &p, m, None);
            }
            return;
        }
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        if let Some(e) = &st.extrude {
            let (dx, dy) = (e.dx * self.px, e.dy * self.px);
            let n = (dx.hypot(dy) / 1.5).ceil().clamp(1.0, 160.0) as usize;
            for i in (1..=n).rev() {
                let k = i as f32 / n as f32;
                // Slightly darker towards the back gives the block some volume.
                let c = [e.color[0] * (1.0 - 0.35 * k), e.color[1] * (1.0 - 0.35 * k), e.color[2] * (1.0 - 0.35 * k), e.color[3]];
                paint.set_color(color(c, op));
                out.fill_path(path, &paint, FillRule::Winding, ts.post_translate(dx * k, dy * k), None);
            }
        }
        if let Some(s) = &st.stroke {
            if s.width > 0.0 && it.trim.1 > it.trim.0 {
                let c = if hollow || l.shape.is_some() { it.color.unwrap_or(s.color) } else { s.color };
                paint.set_color(color(c, op));
                let shape = l.shape.is_some();
                // Text strokes are drawn double width; the inner half is covered or cut.
                let mut sk = Stroke {
                    width: s.width * unit * if shape { 1.0 } else { 2.0 },
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Default::default()
                };
                if it.trim.0 <= 0.0 && it.trim.1 >= 1.0 {
                    out.stroke_path(path, &paint, &sk, ts, None);
                } else {
                    for c in contours(path) {
                        let len = contour_lengths(&c).iter().sum::<f32>().max(0.001);
                        let (a, b) = (it.trim.0.max(0.0) * len, it.trim.1.min(1.0) * len);
                        sk.dash = StrokeDash::new(vec![(b - a).max(0.001), len * 2.0 + 10.0], -a);
                        out.stroke_path(&c, &paint, &sk, ts, None);
                    }
                }
                if hollow && !shape {
                    paint.set_color(Color::BLACK);
                    paint.blend_mode = BlendMode::DestinationOut;
                    out.fill_path(path, &paint, FillRule::Winding, ts, None);
                    paint.blend_mode = BlendMode::SourceOver;
                }
            }
        }
        let f = it.fill * op;
        if f <= 0.002 {
            return;
        }
        if let Some((o, base)) = &it.art {
            let Some(c) = &o.color else { return };
            let k = base.sx * ts.sx.hypot(ts.ky);
            let img = c.image(c.area.width().max(c.area.height()) * k);
            let m = Transform::from_scale(c.area.width() / img.width() as f32, c.area.height() / img.height() as f32)
                .post_translate(c.area.left(), c.area.top())
                .post_concat(*base);
            paint.shader = Pattern::new(img.as_ref(), SpreadMode::Pad, FilterQuality::Bilinear, f.min(1.0), m);
            out.fill_path(path, &paint, FillRule::Winding, ts, None);
            return;
        }
        match &st.fill {
            Some(Fill::None) => return,
            Some(Fill::Linear { angle, stops }) if it.color.is_none() => {
                let r = match (&l.shape, l.texts.first()) {
                    (Some((_, r, _)), _) => *r,
                    (_, Some((_, lay))) => lay.bbox,
                    _ => return,
                };
                let a = angle.to_radians();
                let (w, h) = (r.x1 - r.x0, r.y1 - r.y0);
                let (cx, cy) = ((r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0);
                let e = (a.cos().abs() * w + a.sin().abs() * h) / 2.0;
                let g = stops.iter().map(|(p, c)| GradientStop::new(*p, color(*c, f))).collect();
                let mapped = it.owned.is_some() && it.outline.is_some();
                let lt = if mapped {
                    place(&l.layer).post_concat(
                        Transform::from_scale(self.px, self.px)
                            .post_translate(self.scene.w as f32 / 2.0, self.scene.h as f32 / 2.0),
                    )
                } else {
                    it.place.invert().unwrap_or_default()
                };
                match LinearGradient::new(
                    Point::from_xy(cx - a.cos() * e, cy - a.sin() * e),
                    Point::from_xy(cx + a.cos() * e, cy + a.sin() * e),
                    g,
                    SpreadMode::Pad,
                    lt,
                ) {
                    Some(s) => paint.shader = s,
                    None => paint.set_color(color(base_color(st), f)),
                }
            }
            _ => paint.set_color(color(it.color.unwrap_or(base_color(st)), f)),
        }
        out.fill_path(path, &paint, FillRule::Winding, ts, None);
    }
}

fn recolor(p: &mut Pixmap, c: Rgba) {
    let q = [c[0], c[1], c[2], 1.0].map(|v| (v * c[3] * 255.0).clamp(0.0, 255.0) as u32);
    for d in p.data_mut().chunks_exact_mut(4) {
        let a = d[3] as u32;
        if a > 0 {
            for i in 0..4 {
                d[i] = mul255(q[i], a) as u8;
            }
        }
    }
}

fn place(l: &Layer) -> Transform {
    let mut m = Transform::from_scale(l.scale, l.scale);
    if l.rot != 0.0 {
        m = m.post_concat(Transform::from_rotate(l.rot));
    }
    m.post_translate(l.pos[0], l.pos[1])
}

fn base_color(s: &Style) -> Rgba {
    match &s.fill {
        Some(Fill::Solid { color }) => *color,
        Some(Fill::Linear { stops, .. }) if !stops.is_empty() => stops[0].1,
        Some(Fill::None) => s.stroke.as_ref().map(|s| s.color).unwrap_or([1.0; 4]),
        _ => [1.0; 4],
    }
}

impl Rt {
    fn new(layer: Layer, px: f32, fps: f32) -> Result<Rt, String> {
        let mut by_unit: [Vec<Track>; 4] = Default::default();
        let mut solo: Vec<Vec<Track>> = vec![];
        let mut zoom = layer.scale;
        for t in &layer.tracks {
            if let Some(i) = t.only.filter(|_| t.u as usize == 3) {
                if solo.len() <= i {
                    solo.resize_with(i + 1, Vec::new);
                }
                solo[i].push(t.clone());
                continue;
            }
            by_unit[t.u as usize].push(t.clone());
            if t.p == Prop::Scale {
                zoom = zoom.max(t.k.iter().map(|k| k.1).fold(1.0, f32::max) * layer.scale);
            }
        }
        let has_weight = layer.tracks.iter().any(|t| t.p == Prop::Weight);
        let (mut texts, mut shape, mut media, mut pieces, mut morph) = (vec![], None, None, vec![], None);
        match &layer.kind {
            Kind::Text(s) => {
                if s.frames.is_empty() {
                    texts.push((f32::MIN, Arc::new(font::layout(s, &s.text)?)));
                }
                let mut seen: HashMap<&str, Arc<Layout>> = HashMap::new();
                for (t, x) in &s.frames {
                    let l = match seen.get(x.as_str()) {
                        Some(l) => l.clone(),
                        None => {
                            let l = Arc::new(font::layout(s, x)?);
                            seen.insert(x, l.clone());
                            l
                        }
                    };
                    texts.push((*t, l));
                }
            }
            Kind::Shape(s) => {
                let mut b = PathBuilder::new();
                for c in &s.path {
                    match (c[0] as i32, c.len()) {
                        (0, 3) => b.move_to(c[1], c[2]),
                        (1, 3) => b.line_to(c[1], c[2]),
                        (2, 7) => b.cubic_to(c[1], c[2], c[3], c[4], c[5], c[6]),
                        (3, _) => b.close(),
                        _ => return Err(format!("bad path command {c:?}")),
                    }
                }
                let p = b.finish().ok_or("empty shape path")?;
                let r = p.bounds();
                let r = Rect { x0: r.left(), y0: r.top(), x1: r.right(), y1: r.bottom() };
                let n = contour_lengths(&p);
                shape = Some((Arc::new(p), r, n));
            }
            Kind::Media(m) => media = Some(Source::open(m, px, fps, zoom)?),
            Kind::Bg(_) => {}
            Kind::Pieces { text, pieces: ps } => {
                texts.push((f32::MIN, Arc::new(font::layout(text, &text.text)?)));
                for p in ps {
                    let mut b = PathBuilder::new();
                    for q in &p.polys {
                        for (i, v) in q.iter().enumerate() {
                            if i == 0 {
                                b.move_to(v[0], v[1])
                            } else {
                                b.line_to(v[0], v[1])
                            }
                        }
                        b.close();
                    }
                    if let Some(q) = b.finish() {
                        let r = q.bounds();
                        pieces.push((Arc::new(q), Rect { x0: r.left(), y0: r.top(), x1: r.right(), y1: r.bottom() }, p.emoji));
                    }
                }
            }
            Kind::Morph { a, b, .. } => {
                let (la, lb) = (font::layout(a, &a.text)?, font::layout(b, &b.text)?);
                morph = Some(Morph::new(&la, &lb, px));
            }
        }
        let fill_media = match &layer.style.fill {
            Some(Fill::Media { media }) => Some(Source::open(media, px, fps, 1.0)?),
            _ => None,
        };
        Ok(Rt { layer, by_unit, solo, texts, shape, media, fill_media, bg: Default::default(), has_weight, pieces, morph })
    }

    fn text_at(&self, t: f32) -> Option<&Arc<Layout>> {
        self.texts.iter().rev().find(|x| x.0 <= t + 1e-4).or(self.texts.first()).map(|x| &x.1)
    }
}

impl Rt {
    fn char_state(&self, i: usize, t: f32, eases: &[Vec<f32>], color: &mut Option<(Rgba, f32)>, base: Rgba) -> Lv {
        let l = eval(&self.by_unit[3], i, t, eases, color, base);
        match self.solo.get(i) {
            Some(s) if !s.is_empty() => apply(l, s, i, t, eases, color, base),
            _ => l,
        }
    }
}

impl Morph {
    fn new(a: &Layout, b: &Layout, px: f32) -> Morph {
        let mut r = a.ink;
        r.join(b.ink);
        let pad = 40.0;
        let s = px.min(1.5);
        let (ox, oy) = (r.x0 - pad, r.y0 - pad);
        let (w, h) = (((r.x1 - r.x0 + pad * 2.0) * s) as usize + 2, ((r.y1 - r.y0 + pad * 2.0) * s) as usize + 2);
        let field = |l: &Layout| {
            let mut p = Pixmap::new(w as u32, h as u32).unwrap();
            let mut paint = Paint { anti_alias: true, ..Default::default() };
            paint.set_color(Color::BLACK);
            for g in &l.glyphs {
                if let Some(q) = &g.font.outline(g.gid, g.weight).path {
                    p.fill_path(q, &paint, FillRule::Winding, g.base().post_translate(-ox, -oy).post_scale(s, s), None);
                }
            }
            sdf(&p)
        };
        let (fa, fb) = rayon::join(|| field(a), || field(b));
        Morph { w, h, ox, oy, s, a: fa, b: fb }
    }
}

/// Signed distance in pixels, negative inside (Felzenszwalb and Huttenlocher).
fn sdf(p: &Pixmap) -> Vec<f32> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let cov: Vec<f32> = p.pixels().iter().map(|q| q.alpha() as f32 / 255.0).collect();
    let run = |inside: bool| {
        // Partly covered pixels start at their sub-pixel distance to the edge.
        let mut f: Vec<f32> = cov
            .iter()
            .map(|c| {
                let c = if inside { 1.0 - c } else { *c };
                if c >= 0.999 {
                    0.0
                } else if c <= 0.001 {
                    1e10
                } else {
                    (0.5 - c).max(0.0).powi(2)
                }
            })
            .collect();
        let line = |f: &mut [f32], off: usize, step: usize, n: usize| {
            let src: Vec<f32> = (0..n).map(|i| f[off + i * step]).collect();
            let (mut v, mut z) = (vec![0usize; n], vec![0f32; n + 1]);
            let mut k = 0;
            z[0] = f32::MIN;
            z[1] = f32::MAX;
            for q in 1..n {
                let x = |r: usize| ((src[q] + (q * q) as f32) - (src[r] + (r * r) as f32)) / (2.0 * (q as f32 - r as f32));
                let mut s = x(v[k]);
                while s <= z[k] && k > 0 {
                    k -= 1;
                    s = x(v[k]);
                }
                if s > z[k] {
                    k += 1;
                }
                v[k] = q;
                z[k] = if k == 0 { f32::MIN } else { s };
                z[k + 1] = f32::MAX;
            }
            k = 0;
            for q in 0..n {
                while z[k + 1] < q as f32 {
                    k += 1;
                }
                f[off + q * step] = (q as f32 - v[k] as f32).powi(2) + src[v[k]];
            }
        };
        for x in 0..w {
            line(&mut f, x, w, h);
        }
        for y in 0..h {
            line(&mut f, y * w, 1, w);
        }
        f
    };
    let (o, i) = (run(false), run(true));
    // Far from any ink the field would be infinite; keep it finite so it blends.
    o.iter().zip(&i).map(|(a, b)| a.sqrt().min(600.0) - b.sqrt().min(600.0)).collect()
}

/// Surface tension: blur, then cut at half height. Shapes that come close fuse.
fn goo(p: &mut Pixmap, d: IRect, r: f32) -> IRect {
    let area = d.grow((r * 1.5) as i32 + 2).clip(p.width(), p.height());
    let mut c = crop(p, area);
    blur(&mut c, r * 0.5);
    for q in c.data_mut().chunks_exact_mut(4) {
        let a = q[3] as f32 / 255.0;
        if a <= 0.0 {
            continue;
        }
        // The edge gets as sharp as the blur was wide.
        let n = ((a - 0.5) * (1.0 + r * 1.5) + 0.5).clamp(0.0, 1.0);
        for v in &mut q[..3] {
            *v = (*v as f32 / a * n).min(255.0 * n) as u8;
        }
        q[3] = (n * 255.0) as u8;
    }
    clear_rect(p, area);
    over(p, &c, area.x0, area.y0, 1.0, BlendMode::SourceOver, None);
    area
}

/// The picture crumbles into grains that the wind carries off.
fn dust(out: &mut Pixmap, src: &Pixmap, d: IRect, p: f32, w: &Dust, px: f32) -> IRect {
    let len = w.dx.hypot(w.dy).max(1e-3);
    let (ux, uy) = (w.dx / len, w.dy / len);
    let s = ((w.size * px).round() as i32).max(1);
    let (sw, sh) = (src.width() as i32, src.height() as i32);
    // How far along the wind a point lies, 0..1, decides when it lets go.
    let (cx, cy) = ((d.x0 + d.x1) as f32 / 2.0, (d.y0 + d.y1) as f32 / 2.0);
    let ext = ((d.x1 - d.x0) as f32 * ux.abs() + (d.y1 - d.y0) as f32 * uy.abs()).max(1.0);
    let mut area = d;
    for gy in 0..(d.y1 - d.y0 + s - 1) / s {
        for gx in 0..(d.x1 - d.x0 + s - 1) / s {
            let (x, y) = (d.x0 + gx * s, d.y0 + gy * s);
            let mut c = [0u32; 4];
            let mut n = 0;
            for j in y..(y + s).min(sh) {
                for i in x..(x + s).min(sw) {
                    let o = ((j * sw + i) * 4) as usize;
                    for z in 0..4 {
                        c[z] += src.data()[o + z] as u32;
                    }
                    n += 1;
                }
            }
            if n == 0 || c[3] == 0 {
                continue;
            }
            let id = (gx as u32).wrapping_mul(7351) ^ (gy as u32).wrapping_mul(91193) ^ w.seed;
            let (r1, r2, r3) = (rnd(id, 1), rnd(id, 2), rnd(id, 3));
            let along = ((x as f32 - cx) * ux + (y as f32 - cy) * uy) / ext + 0.5;
            // Ragged front: clumps leave together, single grains linger.
            let front = 0.5 + 0.5 * noise1(x as f32 / (46.0 * px) + 9.0 * noise1(y as f32 / (60.0 * px), 5), 3);
            let start = (1.0 - along) * 0.42 + front * 0.12 + r1 * 0.08;
            let q = ((p - start) / 0.38).min(1.0);
            if q <= 0.0 {
                for j in y..(y + s).min(sh) {
                    let (a, b) = (((j * sw + x) * 4) as usize, ((j * sw + (x + s).min(sw)) * 4) as usize);
                    out.data_mut()[a..b].copy_from_slice(&src.data()[a..b]);
                }
                continue;
            }
            if q >= 1.0 {
                continue;
            }
            let e = q.powf(1.7);
            let sw1 = noise1(x as f32 / (90.0 * px) + q * 1.6, 11 + (gy / 26) as u32) * 110.0;
            let sw2 = noise1(y as f32 / (80.0 * px) + q * 1.9, 12 + (gx / 26) as u32) * 110.0;
            let far = (260.0 + 420.0 * r2) * e;
            let nx = x + ((ux * far + (sw1 + (r3 - 0.5) * 90.0) * e) * px) as i32;
            let ny = y + ((uy * far + (sw2 + (r1 - 0.5) * 90.0) * e) * px) as i32;
            let a = (1.0 - q).powf(1.1) / n as f32;
            let g = if q > 0.55 { (s - 1).max(1) } else { s };
            let col = c.map(|v| (v as f32 * a) as u32);
            for j in ny.max(0)..(ny + g).min(sh) {
                for i in nx.max(0)..(nx + g).min(sw) {
                    let o = ((j * sw + i) * 4) as usize;
                    let e = &mut out.data_mut()[o..o + 4];
                    let ia = 255 - col[3].min(255);
                    for z in 0..4 {
                        e[z] = (col[z] + mul255(e[z] as u32, ia)).min(255) as u8;
                    }
                }
            }
            area = area.join(IRect { x0: nx, y0: ny, x1: nx + g, y1: ny + g });
        }
    }
    area.clip(out.width(), out.height())
}
