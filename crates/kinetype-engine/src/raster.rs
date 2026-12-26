//! Pixel helpers: blurs, compositing and sampling on premultiplied RGBA8.
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Integer pixel rectangle, half open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}
impl IRect {
    pub const EMPTY: IRect = IRect { x0: i32::MAX, y0: i32::MAX, x1: i32::MIN, y1: i32::MIN };
    pub fn from_f(x0: f32, y0: f32, x1: f32, y1: f32, pad: f32) -> IRect {
        let c = |v: f32| v.clamp(-1e6, 1e6);
        IRect {
            x0: c(x0 - pad).floor() as i32,
            y0: c(y0 - pad).floor() as i32,
            x1: c(x1 + pad).ceil() as i32,
            y1: c(y1 + pad).ceil() as i32,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
    pub fn clip(&self, w: u32, h: u32) -> IRect {
        IRect { x0: self.x0.max(0), y0: self.y0.max(0), x1: self.x1.min(w as i32), y1: self.y1.min(h as i32) }
    }
    pub fn grow(&self, p: i32) -> IRect {
        if self.is_empty() {
            *self
        } else {
            IRect { x0: self.x0 - p, y0: self.y0 - p, x1: self.x1 + p, y1: self.y1 + p }
        }
    }
    pub fn join(&self, o: IRect) -> IRect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return *self;
        }
        IRect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    pub fn w(&self) -> usize {
        (self.x1 - self.x0).max(0) as usize
    }
    pub fn h(&self) -> usize {
        (self.y1 - self.y0).max(0) as usize
    }
}

pub fn crop(src: &Pixmap, r: IRect) -> Pixmap {
    let mut out = Pixmap::new(r.w().max(1) as u32, r.h().max(1) as u32).unwrap();
    let c = r.clip(src.width(), src.height());
    if c.is_empty() {
        return out;
    }
    let (sw, ow) = (src.width() as usize * 4, out.width() as usize * 4);
    let n = c.w() * 4;
    for y in c.y0..c.y1 {
        let s = y as usize * sw + c.x0 as usize * 4;
        let d = (y - r.y0) as usize * ow + (c.x0 - r.x0) as usize * 4;
        out.data_mut()[d..d + n].copy_from_slice(&src.data()[s..s + n]);
    }
    out
}

pub fn clear_rect(p: &mut Pixmap, r: IRect) {
    let r = r.clip(p.width(), p.height());
    if r.is_empty() {
        return;
    }
    let w = p.width() as usize * 4;
    for y in r.y0 as usize..r.y1 as usize {
        p.data_mut()[y * w + r.x0 as usize * 4..y * w + r.x1 as usize * 4].fill(0);
    }
}

fn box_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let norm = 65536 / (2 * r as u32 + 1);
    for y in 0..h {
        let s = &src[y * w * 4..(y + 1) * w * 4];
        let d = &mut dst[y * w * 4..(y + 1) * w * 4];
        let mut acc = [0u32; 4];
        for x in 0..r.min(w) {
            for c in 0..4 {
                acc[c] += s[x * 4 + c] as u32;
            }
        }
        for x in 0..w {
            if x + r < w {
                for c in 0..4 {
                    acc[c] += s[(x + r) * 4 + c] as u32;
                }
            }
            for c in 0..4 {
                d[x * 4 + c] = ((acc[c] * norm + 32768) >> 16) as u8;
            }
            if x >= r {
                for c in 0..4 {
                    acc[c] -= s[(x - r) * 4 + c] as u32;
                }
            }
        }
    }
}
fn box_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize) {
    let norm = 65536 / (2 * r as u32 + 1);
    let n = w * 4;
    let mut acc = vec![0u32; n];
    for y in 0..r.min(h) {
        for (a, s) in acc.iter_mut().zip(&src[y * n..(y + 1) * n]) {
            *a += *s as u32;
        }
    }
    for y in 0..h {
        if y + r < h {
            for (a, s) in acc.iter_mut().zip(&src[(y + r) * n..(y + r + 1) * n]) {
                *a += *s as u32;
            }
        }
        for (d, a) in dst[y * n..(y + 1) * n].iter_mut().zip(&acc) {
            *d = ((*a * norm + 32768) >> 16) as u8;
        }
        if y >= r {
            for (a, s) in acc.iter_mut().zip(&src[(y - r) * n..(y - r + 1) * n]) {
                *a -= *s as u32;
            }
        }
    }
}

/// Gaussian-like blur (three box passes). Large radii run at reduced size.
pub fn blur(p: &mut Pixmap, sigma: f32) {
    if sigma < 0.3 {
        return;
    }
    let f = if sigma > 24.0 {
        8
    } else if sigma > 12.0 {
        4
    } else if sigma > 5.0 {
        2
    } else {
        1
    };
    if f > 1 {
        let mut s = downsample(p, f);
        blur_full(&mut s, sigma / f as f32);
        *p = upsample(&s, p.width(), p.height(), f as f32);
    } else {
        blur_full(p, sigma);
    }
}
fn blur_full(p: &mut Pixmap, sigma: f32) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    // Radii for three passes whose combined variance matches sigma.
    let ideal = (4.0 * sigma * sigma + 1.0).sqrt();
    let lo = ((ideal - 1.0) / 2.0).floor() as usize;
    let var = |r: usize| ((2 * r + 1) as f32).powi(2) - 1.0;
    let want = 12.0 * sigma * sigma;
    let mut tmp = vec![0u8; w * h * 4];
    let mut radii = [lo; 3];
    for i in 0..3 {
        let cur: f32 = radii.iter().map(|r| var(*r)).sum();
        if cur < want {
            radii[i] = lo + 1;
        }
    }
    for r in radii {
        if r == 0 {
            continue;
        }
        box_h(p.data(), &mut tmp, w, h, r);
        box_v(&tmp, p.data_mut(), w, h, r);
    }
}

pub fn downsample(p: &Pixmap, f: usize) -> Pixmap {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (nw, nh) = (w.div_ceil(f), h.div_ceil(f));
    let mut o = Pixmap::new(nw as u32, nh as u32).unwrap();
    let (s, d) = (p.data(), o.data_mut());
    for y in 0..nh {
        for x in 0..nw {
            let mut a = [0u32; 4];
            for yy in y * f..((y + 1) * f).min(h) {
                for xx in x * f..((x + 1) * f).min(w) {
                    for c in 0..4 {
                        a[c] += s[(yy * w + xx) * 4 + c] as u32;
                    }
                }
            }
            for c in 0..4 {
                d[(y * nw + x) * 4 + c] = (a[c] / (f * f) as u32) as u8;
            }
        }
    }
    o
}

pub fn upsample(s: &Pixmap, w: u32, h: u32, f: f32) -> Pixmap {
    let mut o = Pixmap::new(w, h).unwrap();
    let (sw, sh) = (s.width() as usize, s.height() as usize);
    let xs: Vec<(usize, usize, i32)> = (0..w).map(|x| lerp_at(x, f, sw)).collect();
    let src = s.data();
    let mut row = vec![0i32; sw * 4];
    for y in 0..h {
        let (a, b, v) = lerp_at(y, f, sh);
        for (i, r) in row.iter_mut().enumerate() {
            let (p, q) = (src[a * sw * 4 + i] as i32, src[b * sw * 4 + i] as i32);
            *r = (p << 8) + (q - p) * v;
        }
        let d = &mut o.data_mut()[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
        for (x, (a, b, u)) in xs.iter().enumerate() {
            for c in 0..4 {
                let (p, q) = (row[a * 4 + c], row[b * 4 + c]);
                d[x * 4 + c] = (((p << 8) + (q - p) * u + 32768) >> 16) as u8;
            }
        }
    }
    o
}
fn lerp_at(x: u32, f: f32, n: usize) -> (usize, usize, i32) {
    let p = ((x as f32 + 0.5) / f - 0.5).clamp(0.0, (n - 1) as f32);
    let i = p as usize;
    (i, (i + 1).min(n - 1), ((p - i as f32) * 256.0) as i32)
}

/// Bilinear sample with transparent or clamped edges; premultiplied floats.
#[inline]
pub fn sample(p: &Pixmap, x: f32, y: f32) -> [f32; 4] {
    let (w, h) = (p.width() as i32, p.height() as i32);
    let (x, y) = ((x - 0.5).clamp(0.0, (w - 1) as f32), (y - 0.5).clamp(0.0, (h - 1) as f32));
    let (i, j) = (x as i32, y as i32);
    let (u, v) = (x - i as f32, y - j as f32);
    let d = p.data();
    let at = |i: i32, j: i32| ((j.min(h - 1) * w + i.min(w - 1)) * 4) as usize;
    let (a, b, c, e) = (at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1));
    let mut o = [0.0; 4];
    for k in 0..4 {
        let t = d[a + k] as f32 * (1.0 - u) + d[b + k] as f32 * u;
        let s = d[c + k] as f32 * (1.0 - u) + d[e + k] as f32 * u;
        o[k] = t * (1.0 - v) + s * v;
    }
    o
}

/// Nearest-pixel fast path helper.
#[inline]
pub fn px(r: u8, g: u8, b: u8, a: u8) -> PremultipliedColorU8 {
    PremultipliedColorU8::from_rgba(r.min(a), g.min(a), b.min(a), a).unwrap()
}

#[inline]
pub fn mul255(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

/// Blurring an opaque picture averages in the void outside it. Dividing by the
/// resulting alpha restores full brightness at the borders.
pub fn fill_edges(p: &mut Pixmap) {
    for c in p.data_mut().chunks_exact_mut(4) {
        let a = c[3].max(1) as u32;
        if a < 255 {
            for v in &mut c[..3] {
                *v = (*v as u32 * 255 / a).min(255) as u8;
            }
            c[3] = 255;
        }
    }
}
