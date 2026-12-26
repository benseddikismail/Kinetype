//! Whole-frame effects and transitions between shots.
use crate::ir::{hash, rnd, Fx, Rgba, Transition};
use crate::raster::{blur, downsample, mul255, sample, upsample};
use std::sync::OnceLock;
use tiny_skia::{BlendMode, Color, FillRule, LineCap, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

#[derive(Default)]
pub struct Cache {
    vig: OnceLock<Vec<u8>>,
}

/// Progress of a timed effect, or `None` when it is not active.
pub fn phase(f: &Fx, t: f32) -> Option<f32> {
    match f.d {
        None => (t >= f.t).then_some(0.0),
        Some(d) => (t >= f.t - 1e-4 && t < f.t + d).then(|| ((t - f.t) / d.max(1e-6)).clamp(0.0, 1.0)),
    }
}

fn tint(p: &mut Pixmap, c: Rgba, a: f32) {
    let k = (a.clamp(0.0, 1.0) * 256.0) as i32;
    let c = [(c[0] * 255.0) as i32, (c[1] * 255.0) as i32, (c[2] * 255.0) as i32, 255];
    for q in p.data_mut().chunks_exact_mut(4) {
        for i in 0..4 {
            q[i] = (q[i] as i32 + (((c[i] - q[i] as i32) * k) >> 8)) as u8;
        }
    }
}

pub fn chroma(p: &mut Pixmap, dx: i32) {
    if dx == 0 {
        return;
    }
    let w = p.width() as usize;
    let mut row = vec![0u8; w * 4];
    for r in p.data_mut().chunks_exact_mut(w * 4) {
        row.copy_from_slice(r);
        for x in 0..w {
            let a = (x as i32 - dx).clamp(0, w as i32 - 1) as usize;
            let b = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
            r[x * 4] = row[a * 4];
            r[x * 4 + 2] = row[b * 4 + 2];
            r[x * 4 + 3] = row[x * 4 + 3].max(row[a * 4 + 3]).max(row[b * 4 + 3]);
        }
    }
}

fn glitch(p: &mut Pixmap, amount: f32, seed: u32, px: f32) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let n = 6 + (rnd(seed, 1) * 9.0) as u32;
    let mut row = vec![0u8; w * 4];
    for i in 0..n {
        let y0 = (rnd(seed, i * 3 + 2) * h as f32) as usize;
        let hh = (rnd(seed, i * 3 + 3) * 90.0 * px) as usize + 2;
        let dx = ((rnd(seed, i * 3 + 4) - 0.5) * 260.0 * amount * px) as i32;
        for y in y0..(y0 + hh).min(h) {
            let r = &mut p.data_mut()[y * w * 4..(y + 1) * w * 4];
            row.copy_from_slice(r);
            for x in 0..w {
                let s = (x as i32 - dx).rem_euclid(w as i32) as usize;
                r[x * 4..x * 4 + 4].copy_from_slice(&row[s * 4..s * 4 + 4]);
            }
        }
    }
    chroma(p, ((rnd(seed, 99) * 0.8 + 0.4) * 16.0 * amount * px) as i32);
}

/// Radial blur from the centre; used for punches and zoom transitions.
fn zoom_blur(p: &mut Pixmap, amount: f32) {
    if amount < 0.012 {
        return;
    }
    let small = downsample(p, 2);
    let (w, h) = (small.width() as usize, small.height() as usize);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let mut o = Pixmap::new(w as u32, h as u32).unwrap();
    const N: usize = 10;
    let (s, d) = (small.data(), o.data_mut());
    for y in 0..h {
        for x in 0..w {
            let mut a = [0u32; 4];
            for i in 0..N {
                let k = 1.0 - amount * (i as f32 + rnd((y * w + x) as u32, 5)) / N as f32;
                let sx = ((x as f32 - cx) * k + cx) as usize;
                let sy = ((y as f32 - cy) * k + cy) as usize;
                let j = (sy.min(h - 1) * w + sx.min(w - 1)) * 4;
                for c in 0..4 {
                    a[c] += s[j + c] as u32;
                }
            }
            for c in 0..4 {
                d[(y * w + x) * 4 + c] = (a[c] / N as u32) as u8;
            }
        }
    }
    *p = upsample(&o, p.width(), p.height(), 2.0);
}

pub fn apply(p: &mut Pixmap, fx: &[Fx], t: f32, frame: u32, px: f32, cache: &Cache) {
    let (w, h) = (p.width() as usize, p.height() as usize);
    for f in fx {
        let Some(ph) = phase(f, t) else { continue };
        let fall = (1.0 - ph) * (1.0 - ph);
        let c = f.color.unwrap_or([1.0; 4]);
        match f.kind.as_str() {
            "flash" => tint(p, c, f.amount * fall),
            "fade_in" => tint(p, c, 1.0 - ph),
            "fade_out" => tint(p, c, ph),
            "invert" => {
                for q in p.data_mut().chunks_exact_mut(4) {
                    let a = q[3];
                    for v in &mut q[..3] {
                        *v = a - (*v).min(a);
                    }
                }
            }
            "chroma" => chroma(p, (f.amount * 12.0 * px * if f.d.is_some() { fall } else { 1.0 }).round() as i32),
            "glitch" => {
                // New pattern about 14 times a second, with gaps, reads as digital.
                let s = hash((t * 14.0) as u32 ^ 0xA5);
                if rnd(s, 3) < 0.8 {
                    glitch(p, f.amount, s, px);
                }
            }
            "shockwave" => {
                // A ring of compressed air: pixels are pushed outwards along it.
                let (cx, cy) = (f.pos[0] * px + w as f32 / 2.0, f.pos[1] * px + h as f32 / 2.0);
                let r = (1.0 - (1.0 - ph).powi(3)) * (w.max(h) as f32) * 0.75;
                let band = (70.0 + 110.0 * ph) * px;
                let k = f.amount * 46.0 * px * (1.0 - ph).powf(1.2);
                let src = p.clone();
                let d = p.data_mut();
                for y in 0..h {
                    for x in 0..w {
                        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                        let q = dx * dx + dy * dy;
                        if q > (r + band).powi(2) || (r > band && q < (r - band).powi(2)) {
                            continue;
                        }
                        let l = q.sqrt().max(1.0);
                        let e = (1.0 - (l - r).abs() / band).max(0.0);
                        let s = e * e * (3.0 - 2.0 * e);
                        let c = crate::raster::sample(&src, x as f32 + 0.5 - dx / l * k * s, y as f32 + 0.5 - dy / l * k * s);
                        let i = (y * w + x) * 4;
                        let lift = 1.0 + 0.10 * s * f.amount * (1.0 - ph);
                        for j in 0..4 {
                            d[i + j] = (c[j] * if j < 3 { lift } else { 1.0 }).min(c[3]) as u8;
                        }
                    }
                }
            }
            "sparks" | "confetti" => particles(p, f, ph, t, px),
            "punch" => zoom_blur(p, f.amount * 0.12 * fall),
            "vignette" => {
                let v = cache.vig.get_or_init(|| {
                    (0..w * h)
                        .map(|i| {
                            let (x, y) = ((i % w) as f32 / w as f32 - 0.5, (i / w) as f32 / h as f32 - 0.5);
                            ((1.0 - (x * x + y * y) * 1.7 * f.amount).clamp(0.0, 1.0) * 255.0) as u8
                        })
                        .collect()
                });
                for (q, k) in p.data_mut().chunks_exact_mut(4).zip(v) {
                    for c in &mut q[..3] {
                        *c = mul255(*c as u32, *k as u32) as u8;
                    }
                }
            }
            "grain" => {
                let tile = grain();
                let (ox, oy) = (hash(frame * 2) as usize % 256, hash(frame * 2 + 1) as usize % 256);
                let k = (f.amount * 22.0) as i32;
                for (y, r) in p.data_mut().chunks_exact_mut(w * 4).enumerate() {
                    let tr = &tile[((y + oy) & 255) * 256..][..256];
                    for (x, q) in r.chunks_exact_mut(4).enumerate() {
                        let n = (tr[(x + ox) & 255] as i32 * k) >> 7;
                        let a = q[3] as i32;
                        for c in &mut q[..3] {
                            *c = (*c as i32 + n * a / 255).clamp(0, a) as u8;
                        }
                    }
                }
            }
            "scanlines" => {
                let step = (4.0 * px).max(2.0) as usize;
                let k = ((1.0 - 0.35 * f.amount) * 255.0) as u32;
                for (y, r) in p.data_mut().chunks_exact_mut(w * 4).enumerate() {
                    if (y / (step / 2).max(1)) % 2 == 0 {
                        for q in r.chunks_exact_mut(4) {
                            for c in &mut q[..3] {
                                *c = mul255(*c as u32, k) as u8;
                            }
                        }
                    }
                }
            }
            "letterbox" => {
                let target = w as f32 / f.amount.max(0.1);
                let bar = ((h as f32 - target) / 2.0).max(0.0) as usize;
                let n = bar * w * 4;
                let len = p.data().len();
                for (i, q) in p.data_mut().chunks_exact_mut(4).enumerate() {
                    if i * 4 < n || i * 4 >= len - n {
                        q.copy_from_slice(&[0, 0, 0, 255]);
                    }
                }
            }
            "bloom" => {
                let mut s = downsample(p, 4);
                for q in s.data_mut().chunks_exact_mut(4) {
                    let l = q[0].max(q[1]).max(q[2]) as i32;
                    let k = ((l - 130).max(0) * 2).min(255) as u32;
                    for c in q.iter_mut() {
                        *c = mul255(*c as u32, k) as u8;
                    }
                }
                blur(&mut s, 7.0 * px);
                let up = upsample(&s, p.width(), p.height(), 4.0);
                let k = (f.amount * 0.6 * 256.0) as u32;
                for (a, b) in p.data_mut().iter_mut().zip(up.data()) {
                    // Screen blend keeps highlights from clipping hard.
                    let b = (*b as u32 * k / 256).min(255);
                    *a = (*a as u32 + b - mul255(*a as u32, b)) as u8;
                }
            }
            _ => {}
        }
    }
}

fn grain() -> &'static Vec<i8> {
    static T: OnceLock<Vec<i8>> = OnceLock::new();
    T.get_or_init(|| (0..65536u32).map(|i| ((rnd(i, 1) + rnd(i, 2) + rnd(i, 3) - 1.5) * 84.0) as i8).collect())
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Draw `src` moved by whole pixels over `dst`, replacing it.
fn shift(dst: &mut Pixmap, src: &Pixmap, dx: i32, dy: i32) {
    let r = crate::raster::IRect { x0: dx, y0: dy, x1: dx + src.width() as i32, y1: dy + src.height() as i32 }
        .clip(dst.width(), dst.height());
    if r.is_empty() {
        return;
    }
    let w = dst.width() as usize * 4;
    let n = r.w() * 4;
    for y in r.y0..r.y1 {
        let d = y as usize * w + r.x0 as usize * 4;
        let s = (y - dy) as usize * w + (r.x0 - dx) as usize * 4;
        dst.data_mut()[d..d + n].copy_from_slice(&src.data()[s..s + n]);
    }
}

fn zoomed(p: &Pixmap, k: f32, rot: f32) -> Pixmap {
    let (w, h) = (p.width(), p.height());
    let mut o = Pixmap::new(w, h).unwrap();
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let (s, c) = rot.sin_cos();
    let (c, s) = (c / k, s / k);
    for y in 0..h {
        for x in 0..w {
            let (ux, uy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let v = sample(p, ux * c + uy * s + cx, -ux * s + uy * c + cy);
            let i = ((y * w + x) * 4) as usize;
            for j in 0..4 {
                o.data_mut()[i + j] = v[j] as u8;
            }
        }
    }
    o
}

/// Directional blur for whip pans.
fn streak(p: &mut Pixmap, n: i32, vertical: bool) {
    if n < 2 {
        return;
    }
    let (w, h) = (p.width() as i32, p.height() as i32);
    let src = p.data().to_vec();
    let (len, other) = if vertical { (h, w) } else { (w, h) };
    let at = |i: i32, o: i32| {
        if vertical {
            (i.clamp(0, h - 1) * w + o) as usize * 4
        } else {
            (o * w + i.clamp(0, w - 1)) as usize * 4
        }
    };
    let d = p.data_mut();
    for o in 0..other {
        let mut a = [0i32; 4];
        for k in -n..n {
            for c in 0..4 {
                a[c] += src[at(k, o) + c] as i32;
            }
        }
        for i in 0..len {
            for c in 0..4 {
                a[c] += src[at(i + n, o) + c] as i32;
                d[at(i, o) + c] = (a[c] / (2 * n + 1)) as u8;
                a[c] -= src[at(i - n, o) + c] as i32;
            }
        }
    }
}

/// Blend per pixel: `m(x, y)` returns how much of `b` shows.
fn mask(a: &mut Pixmap, b: &Pixmap, m: impl Fn(f32, f32) -> f32) {
    let w = a.width() as usize;
    for (i, (p, q)) in a.data_mut().chunks_exact_mut(4).zip(b.data().chunks_exact(4)).enumerate() {
        let k = m((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
        if k >= 1.0 {
            p.copy_from_slice(q);
        } else if k > 0.0 {
            for c in 0..4 {
                p[c] = (p[c] as f32 + (q[c] as f32 - p[c] as f32) * k + 0.5) as u8;
            }
        }
    }
}

/// Combine outgoing `a` and incoming `b`. `p` is eased progress, `v` its speed.
pub fn transition(tr: &Transition, mut a: Pixmap, mut b: Pixmap, p: f32, v: f32, t: f32, px: f32) -> Pixmap {
    let (w, h) = (a.width() as f32, a.height() as f32);
    let ang = tr.angle.to_radians();
    let (dx, dy) = (ang.cos(), ang.sin());
    let color = tr.color.unwrap_or([1.0; 4]);
    match tr.kind.as_str() {
        "wipe" => {
            let ext = dx.abs() * w + dy.abs() * h;
            let edge = p * (ext + 2.0) - ext / 2.0 - 1.0;
            mask(&mut a, &b, |x, y| (edge - ((x - w / 2.0) * dx + (y - h / 2.0) * dy) + 0.5).clamp(0.0, 1.0));
            a
        }
        "color_wipe" => {
            // A band of colour leads, then the next shot follows behind it.
            let ext = dx.abs() * w + dy.abs() * h;
            let e = |q: f32| q.clamp(0.0, 1.0) * (ext + 2.0) - ext / 2.0 - 1.0;
            let (e1, e2) = (e(p * 1.45), e(p * 1.45 - 0.45));
            let mut c = Pixmap::new(a.width(), a.height()).unwrap();
            c.fill(tiny_skia::Color::from_rgba(color[0], color[1], color[2], 1.0).unwrap());
            let along = |x: f32, y: f32| (x - w / 2.0) * dx + (y - h / 2.0) * dy;
            mask(&mut a, &c, |x, y| (e1 - along(x, y) + 0.5).clamp(0.0, 1.0));
            mask(&mut a, &b, |x, y| (e2 - along(x, y) + 0.5).clamp(0.0, 1.0));
            a
        }
        "push" | "whip" => {
            let vertical = dy.abs() > dx.abs();
            let (sx, sy) = if vertical { (0.0, dy.signum()) } else { (dx.signum(), 0.0) };
            if tr.kind == "whip" {
                let n = (v * if vertical { h } else { w } * 0.02) as i32;
                streak(&mut a, n, vertical);
                streak(&mut b, n, vertical);
            }
            let (ox, oy) = ((sx * p * w).round() as i32, (sy * p * h).round() as i32);
            let mut o = Pixmap::new(a.width(), a.height()).unwrap();
            shift(&mut o, &a, -ox, -oy);
            shift(&mut o, &b, (sx * w) as i32 - ox, (sy * h) as i32 - oy);
            o
        }
        "zoom" => {
            // Fly into A; B arrives from behind, settling to full size.
            let za = zoomed(&a, 1.0 + 2.2 * p, 0.0);
            let zb = zoomed(&b, 0.55 + 0.45 * p + 0.0001, 0.0);
            let mut o = za;
            let k = smooth(0.25, 0.65, p);
            mask(&mut o, &zb, |_, _| k);
            zoom_blur(&mut o, (v * 0.09).min(0.3));
            o
        }
        "spin" => {
            let dirn = if tr.angle < 0.0 { -1.0 } else { 1.0 };
            let za = zoomed(&a, 1.0 + 1.3 * p, dirn * p * 1.6);
            let zb = zoomed(&b, 2.3 - 1.3 * p, dirn * (p - 1.0) * 1.6);
            let mut o = za;
            let k = smooth(0.4, 0.6, p);
            mask(&mut o, &zb, |_, _| k);
            zoom_blur(&mut o, (v * 0.06).min(0.25));
            o
        }
        "iris" => {
            let r = p * w.hypot(h) / 2.0 * 1.02;
            mask(&mut a, &b, |x, y| (r - (x - w / 2.0).hypot(y - h / 2.0) + 0.5).clamp(0.0, 1.0));
            a
        }
        "shutter" => {
            let n = tr.n.max(2.0);
            let ext = dx.abs() * w + dy.abs() * h;
            mask(&mut a, &b, |x, y| {
                let u = (((x - w / 2.0) * dx + (y - h / 2.0) * dy) / ext + 0.5) * n;
                let q = (p * 1.6 - u.floor() / n * 0.6).clamp(0.0, 1.0);
                if q >= 1.0 {
                    return 1.0;
                }
                ((q - u.fract()) * ext / n + 0.5).clamp(0.0, 1.0) * if q <= 0.0 { 0.0 } else { 1.0 }
            });
            a
        }
        "blocks" => {
            let n = tr.n.max(2.0);
            let s = w / n;
            mask(&mut a, &b, |x, y| if rnd((x / s) as u32, (y / s) as u32 + 40) < p * 1.001 { 1.0 } else { 0.0 });
            a
        }
        "ink" => {
            // Low-frequency noise threshold: the next shot bleeds through.
            let g = 90.0 * px;
            let vn = |x: f32, y: f32| {
                let (i, j) = (x.floor(), y.floor());
                let (u, v) = (x - i, y - j);
                let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
                let q = |a: f32, b: f32| rnd((i + a) as u32, (j + b) as u32 + 71);
                (q(0.0, 0.0) * (1.0 - u) + q(1.0, 0.0) * u) * (1.0 - v) + (q(0.0, 1.0) * (1.0 - u) + q(1.0, 1.0) * u) * v
            };
            mask(&mut a, &b, |x, y| {
                let d = (x - w / 2.0).hypot(y - h / 2.0) / w.hypot(h) * 2.0;
                let n = vn(x / g, y / g) * 0.55 + vn(x / g * 2.7, y / g * 2.7) * 0.3 + vn(x / g * 7.0, y / g * 7.0) * 0.15;
                ((p * 1.7 - 0.02 - (n * 0.6 + d * 0.9)) * 26.0).clamp(0.0, 1.0)
            });
            a
        }
        "flash" => {
            let mut o = if p < 0.35 { a } else { b };
            let k = if p < 0.35 { (p / 0.35).powi(2) } else { (1.0 - (p - 0.35) / 0.65).powi(2) };
            tint(&mut o, color, k);
            o
        }
        "glitch" => {
            let s = hash((t * 24.0) as u32);
            let mut o = if rnd(s, 7) < p { b } else { a };
            glitch(&mut o, 1.3 * (1.0 - (2.0 * p - 1.0).abs()) + 0.2, s, px);
            o
        }
        "blur" => {
            let k = (1.0 - (2.0 * p - 1.0).abs()) * 26.0 * px;
            mask(&mut a, &b, |_, _| smooth(0.3, 0.7, p));
            let opaque = a.data()[3] == 255;
            blur(&mut a, k);
            if opaque {
                crate::raster::fill_edges(&mut a);
            }
            a
        }
        _ => {
            mask(&mut a, &b, |_, _| p);
            a
        }
    }
}

/// Ballistic particles thrown from a point; closed form, so any frame can be drawn.
fn particles(p: &mut Pixmap, f: &Fx, ph: f32, t: f32, px: f32) {
    let sparks = f.kind == "sparks";
    let d = f.d.unwrap_or(1.0);
    let s = ph * d;
    let (w, h) = (p.width() as f32, p.height() as f32);
    let n = (f.amount * if sparks { 170.0 } else { 150.0 }) as u32;
    const PARTY: [Rgba; 6] = [
        [1.0, 0.23, 0.19, 1.0],
        [1.0, 0.81, 0.0, 1.0],
        [0.18, 0.3, 1.0, 1.0],
        [0.2, 0.84, 0.55, 1.0],
        [1.0, 0.31, 0.64, 1.0],
        [0.36, 0.17, 1.0, 1.0],
    ];
    let _ = t;
    let base = (f.t * 1000.0) as u32;
    for i in 0..n {
        let r = |k: u32| rnd(base ^ i.wrapping_mul(7919), k);
        let a = if sparks { r(1) * std::f32::consts::TAU } else { -std::f32::consts::FRAC_PI_2 + (r(1) - 0.5) * 2.5 };
        let v = if sparks { 700.0 + 2900.0 * r(2) * r(2) } else { 900.0 + 1500.0 * r(2) };
        let drag = if sparks { 3.4 } else { 2.3 };
        let g = if sparks { 900.0 } else { 1100.0 };
        let at = |s: f32| {
            let q = (1.0 - (-drag * s).exp()) / drag;
            // With drag, falling settles at a terminal speed.
            let fall = g / drag * (s - q);
            ((f.pos[0] + a.cos() * v * q) * px + w / 2.0, (f.pos[1] + a.sin() * v * q + fall) * px + h / 2.0)
        };
        let life = d * (0.45 + 0.55 * r(3));
        if s >= life {
            continue;
        }
        let q = s / life;
        let (x, y) = at(s);
        let mut pb = PathBuilder::new();
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        if sparks {
            let (x0, y0) = at((s - 0.03 - 0.035 * r(4)).max(0.0));
            if (x - x0).hypot(y - y0) < 0.3 {
                continue;
            }
            let c = f.color.unwrap_or([1.0, 0.72 - 0.3 * q, 0.3 - 0.25 * q, 1.0]);
            pb.move_to(x0, y0);
            pb.line_to(x, y);
            let hot = 1.0 - q;
            paint.set_color(
                Color::from_rgba(c[0], c[1] + (1.0 - c[1]) * hot * 0.6, c[2] + (1.0 - c[2]) * hot * 0.6, (1.0 - q * q).max(0.0))
                    .unwrap(),
            );
            paint.blend_mode = BlendMode::Plus;
            let st = Stroke { width: (2.0 + 4.5 * r(5)) * px * (1.0 - 0.6 * q), line_cap: LineCap::Round, ..Default::default() };
            if let Some(path) = pb.finish() {
                p.stroke_path(&path, &paint, &st, Transform::identity(), None);
            }
        } else {
            let c = f.color.unwrap_or(PARTY[i as usize % 6]);
            let (bw, bh) = ((9.0 + 9.0 * r(4)) * px, (14.0 + 12.0 * r(5)) * px);
            // Tumbling paper: one axis shrinks and grows, the lit side changes.
            let turn = (s * (5.0 + 9.0 * r(6)) + r(7) * 6.0).cos();
            let rot = (s * (r(8) - 0.5) * 900.0) + r(9) * 360.0;
            let k = 0.72 + 0.28 * turn;
            pb.push_rect(Rect::from_xywh(-bw / 2.0, -bh / 2.0, bw, bh).unwrap());
            paint.set_color(Color::from_rgba(c[0] * k, c[1] * k, c[2] * k, ((1.0 - q) * 5.0).min(1.0) * c[3]).unwrap());
            if let Some(path) = pb.finish() {
                let m = Transform::from_scale(1.0, turn.abs().max(0.08))
                    .post_concat(Transform::from_rotate(rot))
                    .post_translate(x, y);
                p.fill_path(&path, &paint, FillRule::Winding, m, None);
            }
        }
    }
}
