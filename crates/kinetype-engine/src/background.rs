//! Generated backgrounds. Static parts are drawn once and cached per layer.
use crate::ir::{noise1, rnd, BgSpec, Rgba};
use std::sync::OnceLock;
use tiny_skia::Pixmap;

#[derive(Default)]
pub struct Cache(OnceLock<Pixmap>);

pub struct View {
    pub px: f32,
    pub cam: (f32, f32),
}

fn col(s: &BgSpec, i: usize) -> Rgba {
    s.colors.get(i).or(s.colors.last()).copied().unwrap_or([0.0, 0.0, 0.0, 1.0])
}
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}
/// Ordered-noise dithering keeps dark gradients free of banding.
#[inline]
fn put(d: &mut [u8], i: usize, c: Rgba, x: usize, y: usize) {
    let n = ((52.982_918 * ((0.06711056 * x as f32 + 0.00583715 * y as f32).fract())).fract()) - 0.5;
    for k in 0..3 {
        d[i + k] = (c[k] * 255.0 + 0.5 + n).clamp(0.0, 255.0) as u8;
    }
    d[i + 3] = 255;
}
fn stops(s: &BgSpec, t: f32) -> Rgba {
    let n = s.colors.len().max(1) - 1;
    if n == 0 {
        return col(s, 0);
    }
    let x = t.clamp(0.0, 1.0) * n as f32;
    let i = (x as usize).min(n - 1);
    mix(col(s, i), col(s, i + 1), x - i as f32)
}
fn add(p: &mut Pixmap, x: f32, y: f32, r: f32, c: Rgba, a: f32) {
    let (w, h) = (p.width() as i32, p.height() as i32);
    let (x0, x1) = (((x - r) as i32).max(0), ((x + r) as i32 + 2).min(w));
    let (y0, y1) = (((y - r) as i32).max(0), ((y + r) as i32 + 2).min(h));
    for yy in y0..y1 {
        for xx in x0..x1 {
            let d = ((xx as f32 + 0.5 - x).powi(2) + (yy as f32 + 0.5 - y).powi(2)) / (r * r);
            if d < 1.0 {
                let k = (1.0 - d) * (1.0 - d) * a * 255.0;
                let i = ((yy * w + xx) * 4) as usize;
                let q = &mut p.data_mut()[i..i + 3];
                for j in 0..3 {
                    q[j] = (q[j] as f32 + c[j] * k).min(255.0) as u8;
                }
            }
        }
    }
}

pub fn draw(out: &mut Pixmap, s: &BgSpec, t: f32, cache: &Cache, v: &View) {
    let (w, h) = (out.width() as usize, out.height() as usize);
    let (fw, fh) = (w as f32, h as f32);
    let px = v.px;
    let time = t * s.speed;
    match s.name.as_str() {
        "gradient" | "radial" => {
            let build = |shift: f32| {
                let mut p = Pixmap::new(w as u32, h as u32).unwrap();
                let a = (s.angle + shift).to_radians();
                let (dx, dy) = (a.cos(), a.sin());
                let ext = (dx.abs() * fw + dy.abs() * fh).max(1.0);
                let diag = fw.hypot(fh) / 2.0;
                let radial = s.name == "radial";
                let lut: Vec<Rgba> = (0..1024).map(|i| stops(s, i as f32 / 1023.0)).collect();
                for y in 0..h {
                    for x in 0..w {
                        let (ux, uy) = (x as f32 - fw / 2.0, y as f32 - fh / 2.0);
                        let g = if radial { ux.hypot(uy) / diag / s.size } else { (ux * dx + uy * dy) / ext + 0.5 };
                        put(p.data_mut(), (y * w + x) * 4, lut[(g.clamp(0.0, 1.0) * 1023.0) as usize], x, y);
                    }
                }
                p
            };
            if s.speed == 0.0 || s.name == "radial" {
                out.data_mut().copy_from_slice(cache.0.get_or_init(|| build(0.0)).data());
            } else {
                *out = build(time * 12.0);
            }
        }
        "dust" => {
            // Near-black stage with a faint warm falloff and drifting motes.
            let base = cache.0.get_or_init(|| {
                let mut p = Pixmap::new(w as u32, h as u32).unwrap();
                for y in 0..h {
                    for x in 0..w {
                        let (ux, uy) = ((x as f32 / fw - 0.5) * 1.15, (y as f32 / fh - 0.5) * 1.15);
                        let g = (1.0 - (ux * ux + uy * uy) * 1.9).clamp(0.0, 1.0);
                        let c = mix(col(s, 0), col(s, 1), g * g);
                        put(p.data_mut(), (y * w + x) * 4, c, x, y);
                    }
                }
                p
            });
            out.data_mut().copy_from_slice(base.data());
            let n = (110.0 * s.amount) as u32;
            let c = col(s, 2);
            for i in 0..n {
                let r = |k| rnd(i * 7 + k, s.seed + 11);
                let z = 0.35 + r(0) * 0.9; // depth: near motes are bigger and faster
                let wrap = |v: f32| v.rem_euclid(1.2) - 0.1;
                let x = wrap(r(1) + time * (r(2) - 0.5) * 0.05 * z + noise1(time * 0.25 + r(3) * 90.0, i) * 0.02) * fw
                    + v.cam.0 * z * 0.6;
                let y = wrap(r(4) - time * (0.012 + 0.03 * r(5)) * z + noise1(time * 0.3 + r(6) * 70.0, i + 999) * 0.02) * fh
                    + v.cam.1 * z * 0.6;
                let big = r(3) > 0.95;
                let rad = if big { 9.0 + 10.0 * r(2) } else { 1.3 + 2.2 * z } * px * s.size;
                let tw = 0.55 + 0.45 * noise1(time * 1.3 + i as f32 * 3.1, 77);
                add(out, x, y, rad.max(1.0), c, tw * if big { 0.16 } else { 0.35 + 0.4 * r(6) });
            }
        }
        "aurora" => {
            // Drifting colour blobs, evaluated coarsely and interpolated.
            let f = 16usize;
            let (cw, ch) = (w.div_ceil(f) + 1, h.div_ceil(f) + 1);
            let asp = fw / fh;
            let n = s.colors.len().max(2) - 1;
            let blobs: Vec<(f32, f32, f32, Rgba)> = (0..n * 2)
                .map(|i| {
                    let k = i as f32;
                    let p = |a: u32| rnd(i as u32 + a, s.seed + 5) * 100.0;
                    (
                        (0.5 + 0.62 * noise1(time * 0.22 + p(1), 3 + i as u32)) * asp,
                        0.5 + 0.62 * noise1(time * 0.19 + p(2), 31 + i as u32),
                        (0.42 + 0.14 * (time * 0.4 + k).sin()) * s.size,
                        col(s, 1 + i % n),
                    )
                })
                .collect();
            let grid: Vec<Rgba> = (0..cw * ch)
                .map(|i| {
                    let (x, y) = ((i % cw * f) as f32 / fh, (i / cw * f) as f32 / fh);
                    let mut c = col(s, 0);
                    for b in &blobs {
                        let d = ((x - b.0).powi(2) + (y - b.1).powi(2)) / (b.2 * b.2);
                        c = mix(c, b.3, (-d * 1.6).exp() * 0.8 * s.amount.min(1.2));
                    }
                    c
                })
                .collect();
            for y in 0..h {
                let (j, v) = (y / f, (y % f) as f32 / f as f32);
                for x in 0..w {
                    let (i, u) = (x / f, (x % f) as f32 / f as f32);
                    let g = |a, b| grid[(j + b) * cw + i + a];
                    let c = mix(mix(g(0, 0), g(1, 0), u), mix(g(0, 1), g(1, 1), u), v);
                    put(out.data_mut(), (y * w + x) * 4, c, x, y);
                }
            }
        }
        "grid" => {
            let step = 90.0 * s.size * px;
            let off = (time * 18.0 * px).rem_euclid(step);
            let (a, b) = (col(s, 0), col(s, 1));
            let lw = (1.6 * px).max(1.0);
            let line = |v: f32| (lw - (v.rem_euclid(step) - step / 2.0).abs()).clamp(0.0, 1.0);
            let lx: Vec<f32> = (0..w).map(|x| line(x as f32 - fw / 2.0 + off)).collect();
            for y in 0..h {
                let ly = line(y as f32 - fh / 2.0 + off);
                let fy = (y as f32 / fh - 0.5) * 2.0;
                for x in 0..w {
                    let fx = (x as f32 / fw - 0.5) * 2.0;
                    let fade = (1.0 - (fx * fx + fy * fy) * 0.45).max(0.0);
                    put(out.data_mut(), (y * w + x) * 4, mix(a, b, lx[x].max(ly) * fade * s.amount), x, y);
                }
            }
        }
        "dots" => {
            // Halftone field with a travelling swell.
            let step = 54.0 * s.size * px;
            let (a, b) = (col(s, 0), col(s, 1));
            for y in 0..h {
                let gy = (y as f32 / step).floor();
                for x in 0..w {
                    let gx = (x as f32 / step).floor();
                    let (cx, cy) = ((gx + 0.5) * step, (gy + 0.5) * step);
                    let wave = 0.5 + 0.5 * ((cx / fh * 5.0 + cy / fh * 3.0) - time * 1.6).sin();
                    let r = step * (0.05 + 0.24 * wave * s.amount);
                    let d = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
                    put(out.data_mut(), (y * w + x) * 4, mix(a, b, (r - d + 0.5).clamp(0.0, 1.0)), x, y);
                }
            }
        }
        "rays" => {
            let n = (12.0 * s.size).round().max(2.0);
            let (a, b) = (col(s, 0), col(s, 1));
            for y in 0..h {
                for x in 0..w {
                    let (ux, uy) = (x as f32 + 0.5 - fw / 2.0, y as f32 + 0.5 - fh / 2.0);
                    let r = ux.hypot(uy);
                    let g = (uy.atan2(ux) + time * 0.25) * n / std::f32::consts::TAU;
                    let e = (0.5 - (g.rem_euclid(1.0) - 0.5).abs() - 0.25) * r * std::f32::consts::TAU / n;
                    put(out.data_mut(), (y * w + x) * 4, mix(a, b, (e + 0.5).clamp(0.0, 1.0) * s.amount), x, y);
                }
            }
        }
        "paper" => {
            // Fibrous paper; optional ruled lines (colour 1 alpha > 0).
            let base = cache.0.get_or_init(|| {
                let mut p = Pixmap::new(w as u32, h as u32).unwrap();
                let (a, b) = (col(s, 0), col(s, 1));
                let vn = |x: f32, y: f32, k: u32| {
                    let (i, j) = (x.floor(), y.floor());
                    let (u, v) = (x - i, y - j);
                    let g =
                        |a: f32, b: f32| rnd((i + a) as i32 as u32, ((j + b) as i32 as u32).wrapping_mul(7919).wrapping_add(k));
                    let (u2, v2) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
                    (g(0.0, 0.0) * (1.0 - u2) + g(1.0, 0.0) * u2) * (1.0 - v2)
                        + (g(0.0, 1.0) * (1.0 - u2) + g(1.0, 1.0) * u2) * v2
                };
                let step = 118.0 * s.size * px;
                for y in 0..h {
                    for x in 0..w {
                        let (ux, uy) = (x as f32 / px, y as f32 / px);
                        let n = (vn(ux / 160.0, uy / 160.0, 1) - 0.5) * 0.030
                            + (vn(ux / 22.0, uy / 5.0, 2) - 0.5) * 0.018
                            + (vn(ux / 1.7, uy / 1.7, 3) - 0.5) * 0.035;
                        let (fx, fy) = (x as f32 / fw - 0.5, y as f32 / fh - 0.5);
                        let vig = (fx * fx + fy * fy) * 0.16;
                        let k = 1.0 + (n - vig) * s.amount;
                        let mut c = [a[0] * k, a[1] * k, a[2] * k, 1.0];
                        let l = ((y as f32 - fh / 2.0).rem_euclid(step) - step / 2.0).abs();
                        c = mix(c, b, ((1.6 * px).max(1.0) - l).clamp(0.0, 1.0) * b[3]);
                        put(p.data_mut(), (y * w + x) * 4, c, x, y);
                    }
                }
                p
            });
            out.data_mut().copy_from_slice(base.data());
        }
        _ => {
            let c = col(s, 0);
            out.fill(
                tiny_skia::Color::from_rgba(
                    c[0].clamp(0.0, 1.0),
                    c[1].clamp(0.0, 1.0),
                    c[2].clamp(0.0, 1.0),
                    c[3].clamp(0.0, 1.0),
                )
                .unwrap(),
            );
        }
    }
}
