//! Procedural sound. Every effect is synthesised, so there are no samples to
//! license, each hit varies slightly, and pitch/length are free parameters.
use crate::ir::{hash, Cue};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::io::Write;
use std::sync::Arc;

pub const SR: f32 = 48000.0;
type Buf = Vec<[f32; 2]>;

pub const SOUNDS: &[(&str, &str)] = &[
    ("impact", "Big cinematic stomp: punch, crack and boom"),
    ("hit", "Tight, dry punch for word-by-word stomps"),
    ("thud", "Soft low knock"),
    ("sub", "Long sub-bass drop"),
    ("whoosh", "Airy pass-by that swells and moves across the stereo field"),
    ("swish", "Short, bright whoosh for small moves"),
    ("pop", "Rounded bubble pop"),
    ("bubble", "Softer, wetter pop"),
    ("click", "Mouse-like click"),
    ("key", "Mechanical keyboard key"),
    ("typewriter", "Typewriter hammer"),
    ("tick", "Tiny clock tick"),
    ("snap", "Finger snap"),
    ("ding", "Clean bell"),
    ("sparkle", "Run of tiny high bells"),
    ("riser", "Tension build-up"),
    ("glitch", "Digital stutter"),
    ("shutter", "Camera shutter"),
    ("scratch", "Quick pen swipe, for underlines and circles"),
    ("pencil", "Pencil on paper, driven by pen speed"),
    ("pen", "Smooth ballpoint, driven by pen speed"),
    ("marker", "Felt marker with a slight squeak, driven by pen speed"),
    ("chalk", "Chalk on a board, driven by pen speed"),
    ("kick", "Drum: kick"),
    ("snare", "Drum: snare"),
    ("clap", "Drum: clap"),
    ("hat", "Drum: closed hi-hat"),
    ("stomp", "Drum: crowd foot stomp"),
    ("taiko", "Drum: huge ceremonial drum"),
    ("wood", "Struck wooden block"),
    ("glass", "Struck glass"),
    ("metal", "Struck steel plate"),
    ("stone", "Heavy stone knock"),
    ("plastic", "Hollow plastic toy brick"),
    ("rubber", "Rubber ball bounce"),
    ("ceramic", "Struck porcelain"),
    ("coin", "Small coin ring"),
    ("shatter", "Glass breaking into many pieces"),
    ("crumble", "Stone falling apart"),
    ("flap", "Card of a split-flap board"),
    ("stamp", "Rubber stamp on a desk"),
    ("neon", "Tube light buzzing into life"),
    ("sand", "Grains blowing away"),
    ("gloop", "Thick liquid drop"),
    ("spacebar", "Deep space bar of a keyboard"),
    ("blip", "Tuned: retro game beep"),
    ("marimba", "Tuned: warm wooden bar"),
    ("kalimba", "Tuned: thumb piano"),
    ("pluck", "Tuned: plucked string"),
    ("musicbox", "Tuned: music box"),
    ("bass", "Tuned: round bass note"),
    ("pad", "Tuned: soft sustained chord voice"),
    ("braam", "Tuned: giant trailer horn"),
];

struct Rng(u32);
impl Rng {
    fn new(seed: u32) -> Rng {
        Rng(hash(seed.wrapping_add(0x1234567)) | 1)
    }
    fn u(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 16777216.0
    }
    fn n(&mut self) -> f32 {
        self.u() * 2.0 - 1.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.u()
    }
}

/// State-variable filter (topology-preserving), stable under fast sweeps.
#[derive(Default, Clone, Copy)]
struct Svf {
    a: f32,
    b: f32,
}
impl Svf {
    /// Returns (low, band, high).
    fn run(&mut self, x: f32, freq: f32, q: f32) -> (f32, f32, f32) {
        let g = (PI * (freq / SR).clamp(0.0002, 0.45)).tan();
        let k = 1.0 / q;
        let a1 = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = a1 * self.a + g * a1 * v3;
        let v2 = self.b + g * a1 * self.a + g * g * a1 * v3;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        (v2, v1 * k, x - k * v1 - v2)
    }
}

fn n(sec: f32) -> usize {
    (sec * SR).max(1.0) as usize
}
fn mono(len: f32, mut f: impl FnMut(f32) -> f32) -> Buf {
    (0..n(len))
        .map(|i| {
            let v = f(i as f32 / SR);
            [v, v]
        })
        .collect()
}
/// Exponential decay with a short click-free attack.
fn env(t: f32, attack: f32, decay: f32) -> f32 {
    (t / attack.max(1e-5)).min(1.0) * (-t.max(0.0) / decay).exp()
}
/// Phase of a sine falling exponentially from `f0` to `f1` with rate `k`.
fn drop_phase(t: f32, f0: f32, f1: f32, k: f32) -> f32 {
    TAU * (f1 * t + (f0 - f1) * (1.0 - (-k * t).exp()) / k)
}

fn synth(c: &Cue) -> Buf {
    let mut r = Rng::new(c.seed.wrapping_mul(31).wrapping_add(c.sound.len() as u32));
    // Loose sounds drift a little from hit to hit; tuned ones must stay in key.
    let p = c.pitch * (1.0 + r.n() * if c.tuned { 0.0 } else { 0.012 });
    let dur = |d: f32| if c.dur > 0.0 { c.dur } else { d };
    match c.sound.as_str() {
        "impact" => {
            let (mut f, mut g, mut h) = (Svf::default(), Svf::default(), Svf::default());
            let mut b = mono(1.5, |t| {
                let w = r.n();
                let boom = drop_phase(t, 170.0 * p, 41.0 * p, 26.0).sin() * env(t, 0.001, 0.34);
                let punch = drop_phase(t, 420.0 * p, 90.0 * p, 60.0).sin() * env(t, 0.0005, 0.045) * 0.7;
                let crack = g.run(w, 3400.0 * p, 0.8).1 * env(t, 0.0003, 0.014) * 0.9;
                let body = f.run(w, 420.0 * p, 0.8).0 * env(t, 0.001, 0.09) * 1.4;
                let tail = h.run(w, (900.0 * (-t * 3.0).exp() + 90.0) * p, 0.7).0 * env(t, 0.02, 0.4) * 0.35;
                ((boom * 1.5 + punch + crack + body + tail) * 1.5).tanh()
            });
            widen(&mut b, 0.011);
            b
        }
        "hit" => {
            let (mut f, mut g) = (Svf::default(), Svf::default());
            mono(0.42, |t| {
                let w = r.n();
                let body = drop_phase(t, 260.0 * p, 62.0 * p, 42.0).sin() * env(t, 0.0006, 0.095);
                let snap = f.run(w, 2300.0 * p, 1.1).1 * env(t, 0.0003, 0.018) * 0.8;
                let air = g.run(w, 5200.0, 0.7).2 * env(t, 0.0005, 0.03) * 0.12;
                ((body * 1.4 + snap + air) * 1.5).tanh()
            })
        }
        "thud" | "stomp" => {
            let big = c.sound == "stomp";
            // Several feet never land at the same instant.
            let feet: Vec<(f32, f32, f32)> = (0..if big { 5 } else { 1 })
                .map(|i| (if i == 0 { 0.0 } else { r.range(0.002, 0.022) }, r.range(0.85, 1.2), r.range(0.5, 1.0)))
                .collect();
            let mut f = Svf::default();
            mono(0.5, |t| {
                let w = r.n();
                let mut v = 0.0;
                let mut e = 0.0;
                for (d, k, a) in &feet {
                    let u = t - d;
                    if u > 0.0 {
                        v += drop_phase(u, 130.0 * p * k, 52.0 * p * k, 34.0).sin() * env(u, 0.002, 0.1) * a;
                        e += env(u, 0.001, 0.03) * a;
                    }
                }
                ((v + f.run(w, 700.0 * p, 0.7).0 * e * if big { 1.1 } else { 0.5 }) * 1.2).tanh()
            })
        }
        "sub" => {
            let d = dur(1.6);
            mono(d, |t| (drop_phase(t, 95.0 * p, 30.0 * p, 2.6).sin() * 1.3).tanh() * env(t, 0.01, d * 0.32) * (1.0 - t / d))
        }
        "whoosh" | "swish" => {
            let sw = c.sound == "swish";
            let d = dur(if sw { 0.24 } else { 0.55 });
            let (lo, hi) = if sw { (900.0, 6200.0) } else { (260.0, 2900.0) };
            let mut fl = [Svf::default(); 6];
            let peak = 0.55;
            (0..n(d))
                .map(|i| {
                    let t = i as f32 / SR / d;
                    let e = if t < peak { (t / peak).powf(2.2) } else { ((1.0 - t) / (1.0 - peak)).powf(1.7) };
                    let fr = (lo + (hi - lo) * (PI * (t / peak / 2.0).min(1.0)).sin().max(0.0).powf(1.5)) * p;
                    // A second, narrower resonance gives the air a "shape".
                    let mut o = [0.0; 2];
                    for ch in 0..2 {
                        let w = r.n();
                        let a = fl[ch].run(w, fr, 0.9).1;
                        let b = fl[2 + ch].run(w, fr * 1.9, 2.4).1;
                        // The extra low-pass removes the hiss that makes noise sound cheap.
                        o[ch] = fl[4 + ch].run(a + b * 0.3, fr * 1.5, 0.7).0 * e;
                    }
                    let pan = (t - 0.5) * 0.9;
                    [o[0] * (1.0 - pan).min(1.0), o[1] * (1.0 + pan).min(1.0)]
                })
                .collect()
        }
        "pop" | "bubble" => {
            let (f0, f1, dk, l) = if c.sound == "pop" { (330.0, 980.0, 0.022, 0.12) } else { (420.0, 1500.0, 0.04, 0.18) };
            let mut ph = 0.0;
            mono(l, |t| {
                let f = (f0 + (f1 - f0) * (1.0 - (-t * 55.0).exp())) * p;
                ph += TAU * f / SR;
                (ph.sin() + 0.15 * (2.0 * ph).sin()) * env(t, 0.0015, dk) + r.n() * env(t, 0.0002, 0.0012) * 0.25
            })
        }
        "click" => {
            let mut f = Svf::default();
            mono(0.09, |t| {
                let w = r.n();
                let e = env(t, 0.0002, 0.0022) + if t > 0.052 { env(t - 0.052, 0.0002, 0.0016) * 0.45 } else { 0.0 };
                f.run(w, 3300.0 * p, 2.2).1 * e
            })
        }
        "key" | "typewriter" => {
            let ty = c.sound == "typewriter";
            let (mut f, mut g, mut h) = (Svf::default(), Svf::default(), Svf::default());
            let tone = r.range(0.88, 1.14) * p;
            let up = r.range(0.055, 0.085);
            let ring = r.range(1900.0, 2500.0);
            mono(if ty { 0.2 } else { 0.15 }, |t| {
                let w = r.n();
                let thock = (TAU * 205.0 * tone * t).sin() * env(t, 0.0008, 0.016) * 0.75;
                let clack = f.run(w, 2700.0 * tone, 1.5).1 * env(t, 0.0002, 0.0045);
                let plate = g.run(w, 1050.0 * tone, 3.0).1 * env(t, 0.0004, 0.011) * 0.7;
                let rel = if t > up { h.run(w, 3900.0 * tone, 1.6).1 * env(t - up, 0.0002, 0.003) * 0.28 } else { 0.0 };
                let metal = if ty {
                    ((TAU * ring * t).sin() + 0.6 * (TAU * ring * 1.52 * t).sin()) * env(t, 0.0004, 0.022) * 0.3
                } else {
                    0.0
                };
                thock + clack + plate + rel + metal
            })
        }
        "tick" => mono(0.05, |t| (TAU * 2350.0 * p * t).sin() * env(t, 0.0003, 0.006) + r.n() * env(t, 0.0001, 0.0012) * 0.5),
        "snap" => {
            let (mut f, mut g) = (Svf::default(), Svf::default());
            mono(0.22, |t| {
                let w = r.n();
                let e = env(t, 0.0002, 0.0035) * 0.6 + if t > 0.009 { env(t - 0.009, 0.0004, 0.017) } else { 0.0 };
                (f.run(w, 1750.0 * p, 2.6).1 + g.run(w, 3500.0 * p, 1.2).1 * 0.4) * e
            })
        }
        "ding" => {
            let d = dur(1.8);
            mono(d, |t| {
                [(1.0, 1.0, 1.0), (2.0, 0.45, 0.7), (3.01, 0.22, 0.45), (4.23, 0.12, 0.28), (5.4, 0.06, 0.16)]
                    .iter()
                    .map(|(k, a, l)| (TAU * 1046.5 * p * k * t).sin() * a * env(t, 0.001, 0.42 * l * d / 1.8))
                    .sum::<f32>()
                    * (1.0 - t / d)
            })
        }
        "sparkle" => {
            let d = dur(0.9);
            let mut b = vec![[0.0; 2]; n(d + 0.5)];
            let scale = [0, 2, 4, 7, 9, 12, 14, 16, 19, 21, 24];
            let m = (d * 17.0) as usize + 3;
            for i in 0..m {
                let t0 = d * i as f32 / m as f32 + r.u() * 0.02;
                let k = scale[((i * scale.len() / m) as i32 + (r.n() * 2.0) as i32).clamp(0, 10) as usize];
                let f = 1568.0 * p * 2f32.powf(k as f32 / 12.0);
                let pan = r.n() * 0.7;
                let a = r.range(0.4, 1.0) * (1.0 - 0.4 * i as f32 / m as f32);
                for j in 0..n(0.3) {
                    let t = j as f32 / SR;
                    let v = ((TAU * f * t).sin() + 0.3 * (TAU * f * 2.76 * t).sin()) * env(t, 0.0008, 0.06) * a;
                    if let Some(q) = b.get_mut(n(t0) + j) {
                        q[0] += v * (1.0 - pan).min(1.0);
                        q[1] += v * (1.0 + pan).min(1.0);
                    }
                }
            }
            b
        }
        "riser" => {
            let d = dur(1.5);
            let mut f = [Svf::default(); 4];
            let (mut a, mut b2) = (0.0f32, 0.0f32);
            (0..n(d))
                .map(|i| {
                    let t = i as f32 / SR / d;
                    let fr = 110.0 * p * 2f32.powf(t * t * 3.0);
                    a = (a + fr / SR).fract();
                    b2 = (b2 + fr * 1.007 / SR).fract();
                    let saw = (a + b2 - 1.0) * 0.22;
                    let trem = 0.75 + 0.25 * (TAU * (4.0 * t + 9.0 * t * t * t) * d).sin();
                    let e = t.powf(2.0) * trem * ((1.0 - t) * 60.0).min(1.0);
                    let c = 350.0 * 2f32.powf(t * 4.4) * p;
                    [0, 1].map(|k| {
                        let v = f[k].run(r.n(), c, 1.3).1;
                        (f[k + 2].run(v, c * 1.6, 0.7).0 + saw) * e
                    })
                })
                .collect()
        }
        "glitch" => {
            let d = dur(0.35);
            let mut b = Vec::with_capacity(n(d));
            while b.len() < n(d) {
                let seg = n(r.range(0.008, 0.045));
                let kind = (r.u() * 4.0) as u32;
                let f = r.range(180.0, 3600.0) * p;
                let hold = 1 + (r.u() * 22.0) as usize;
                let pan = r.n() * 0.6;
                let mut h = 0.0;
                for i in 0..seg {
                    let t = i as f32 / SR;
                    if i % hold == 0 {
                        h = match kind {
                            0 => 0.0,
                            1 => r.n() * 0.7,
                            2 => (TAU * f * t).sin().signum() * 0.55,
                            _ => ((f * t).fract() * 2.0 - 1.0) * 0.6,
                        };
                    }
                    let e = (i.min(seg - i) as f32 / 40.0).min(1.0);
                    b.push([h * e * (1.0 - pan).min(1.0), h * e * (1.0 + pan).min(1.0)]);
                }
            }
            b
        }
        "shutter" => {
            let (mut f, mut g) = (Svf::default(), Svf::default());
            mono(0.24, |t| {
                let w = r.n();
                let e = env(t, 0.0003, 0.006) + if t > 0.075 { env(t - 0.075, 0.0003, 0.01) * 1.1 } else { 0.0 };
                let slide = if t > 0.012 && t < 0.075 { 0.12 } else { 0.0 };
                f.run(w, 2500.0 * p, 1.2).1 * e
                    + g.run(w, 5200.0 * p, 1.0).1 * slide
                    + (TAU * 240.0 * p * t).sin() * env(t, 0.001, 0.012) * 0.4
            })
        }
        "scratch" => {
            let d = dur(0.32);
            let prof: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let q = i as f32 / 24.0;
                    (q * d, (PI * q).sin().powf(0.6))
                })
                .collect();
            pen("marker", &prof, p, &mut r, false)
        }
        "pencil" | "pen" | "marker" | "chalk" => {
            if c.profile.is_empty() {
                let d = dur(0.6);
                let prof: Vec<(f32, f32)> = (0..=60)
                    .map(|i| {
                        let q = i as f32 / 60.0;
                        (q * d, if i == 60 { 0.0 } else { 0.35 + 0.6 * (q * d * 21.0).sin().abs() })
                    })
                    .collect();
                pen(&c.sound, &prof, p, &mut r, true)
            } else {
                pen(&c.sound, &c.profile, p, &mut r, true)
            }
        }
        // Struck objects are modelled as the few frequencies they ring at. The
        // balance between them changes with every hit, as it does in reality.
        "wood" => modal(
            &mut r,
            p,
            640.0,
            0.3,
            &[(1.0, 1.0, 0.045), (2.57, 0.55, 0.022), (4.1, 0.3, 0.012), (6.9, 0.15, 0.007)],
            (2600.0, 0.35, 0.003),
        ),
        "glass" => modal(
            &mut r,
            p,
            2093.0,
            1.0,
            &[(1.0, 1.0, 0.28), (2.32, 0.5, 0.2), (3.84, 0.4, 0.12), (5.2, 0.25, 0.08), (6.9, 0.15, 0.05)],
            (7000.0, 0.25, 0.002),
        ),
        "metal" => modal(
            &mut r,
            p,
            523.25,
            1.6,
            &[
                (1.0, 0.6, 0.5),
                (1.51, 0.5, 0.42),
                (2.67, 0.8, 0.36),
                (3.96, 0.6, 0.26),
                (5.4, 0.5, 0.18),
                (7.9, 0.35, 0.1),
                (10.3, 0.2, 0.06),
            ],
            (5000.0, 0.5, 0.004),
        ),
        "stone" => modal(
            &mut r,
            p,
            210.0,
            0.35,
            &[(1.0, 1.0, 0.03), (1.83, 0.8, 0.022), (3.3, 0.5, 0.012), (5.7, 0.35, 0.007)],
            (1700.0, 0.9, 0.009),
        ),
        "plastic" => modal(
            &mut r,
            p,
            880.0,
            0.25,
            &[(1.0, 1.0, 0.025), (1.72, 0.7, 0.02), (2.9, 0.5, 0.013), (4.8, 0.3, 0.007)],
            (3600.0, 0.5, 0.0025),
        ),
        "ceramic" => modal(
            &mut r,
            p,
            1318.5,
            0.7,
            &[(1.0, 1.0, 0.12), (1.74, 0.6, 0.1), (2.93, 0.5, 0.06), (4.35, 0.35, 0.035), (6.2, 0.2, 0.02)],
            (4800.0, 0.4, 0.002),
        ),
        "coin" => modal(
            &mut r,
            p,
            3136.0,
            1.2,
            &[(1.0, 0.8, 0.35), (1.34, 1.0, 0.4), (2.11, 0.5, 0.2), (2.96, 0.3, 0.12)],
            (8000.0, 0.2, 0.001),
        ),
        "rubber" => mono(0.3, |t| {
            (drop_phase(t, 330.0 * p, 120.0 * p, 38.0).sin() + 0.25 * drop_phase(t, 660.0 * p, 250.0 * p, 38.0).sin())
                * env(t, 0.003, 0.05)
        }),
        "blip" => {
            let d = dur(0.13);
            let mut ph = 0.0f32;
            mono(d, |t| {
                ph = (ph + 523.25 * p * if t < 0.03 { 1.0 } else { 1.5 } / SR).fract();
                let sq = if ph < 0.25 { 1.0 } else { -0.5 };
                sq * (t / 0.001).min(1.0) * (1.0 - t / d).powf(1.2)
            })
        }
        "marimba" => {
            modal(&mut r, p, 523.25, 1.0, &[(1.0, 1.0, 0.24), (3.93, 0.35, 0.05), (9.2, 0.12, 0.016)], (1900.0, 0.12, 0.004))
        }
        "kalimba" => modal(
            &mut r,
            p,
            523.25,
            1.4,
            &[(1.0, 1.0, 0.36), (2.0, 0.12, 0.2), (5.42, 0.3, 0.05), (8.9, 0.1, 0.02)],
            (3000.0, 0.16, 0.003),
        ),
        "musicbox" => modal(
            &mut r,
            p,
            1046.5,
            1.6,
            &[(1.0, 1.0, 0.5), (2.0, 0.2, 0.3), (3.01, 0.25, 0.2), (6.2, 0.12, 0.05)],
            (6000.0, 0.08, 0.001),
        ),
        "spacebar" => modal(
            &mut r,
            p,
            150.0,
            0.25,
            &[(1.0, 1.0, 0.03), (2.3, 0.6, 0.02), (5.1, 0.4, 0.012), (9.0, 0.25, 0.006)],
            (1900.0, 0.8, 0.006),
        ),
        "stamp" => {
            let mut b =
                modal(&mut r, p, 118.0, 0.45, &[(1.0, 1.4, 0.06), (2.1, 0.7, 0.035), (4.7, 0.3, 0.015)], (900.0, 1.0, 0.016));
            // The rubber peels off the paper.
            add(&mut b, 0.13, &modal(&mut r, p, 700.0, 0.08, &[(1.0, 0.12, 0.01)], (2600.0, 0.22, 0.012)), 1.0, 0.0);
            b
        }
        "flap" => {
            let mut b =
                modal(&mut r, p, 480.0, 0.14, &[(1.0, 0.7, 0.012), (2.4, 0.6, 0.008), (4.9, 0.4, 0.005)], (2900.0, 0.8, 0.004));
            add(&mut b, 0.017, &modal(&mut r, p, 760.0, 0.08, &[(1.0, 0.4, 0.007)], (3800.0, 0.5, 0.003)), 0.6, 0.0);
            b
        }
        "shatter" => {
            let d = dur(1.3);
            let mut f = Svf::default();
            let mut b = mono(d, |t| f.run(r.n(), 5200.0 * p, 0.8).1 * (env(t, 0.0005, 0.05) * 1.3 + env(t, 0.03, 0.16) * 0.3));
            add(&mut b, 0.0, &modal(&mut r, p, 340.0, 0.2, &[(1.0, 0.9, 0.03), (2.2, 0.5, 0.02)], (1500.0, 0.6, 0.01)), 0.8, 0.0);
            for i in 0..46 {
                // Pieces land ever more sparsely.
                let t = r.u().powf(2.1) * d * 0.85;
                let f0 = r.range(1500.0, 5600.0);
                let a = r.range(0.12, 0.5) * (1.0 - t / d * 0.6) * if i < 6 { 1.4 } else { 1.0 };
                let k = r.range(0.03, 0.11);
                let m = modal(
                    &mut r,
                    p,
                    f0,
                    0.35,
                    &[(1.0, 1.0, k), (2.31, 0.5, k * 0.6), (3.8, 0.3, k * 0.35)],
                    (7000.0, 0.2, 0.001),
                );
                let pan = r.n() * 0.8;
                add(&mut b, t, &m, a, pan);
            }
            b
        }
        "crumble" => {
            let d = dur(1.4);
            let mut b = vec![[0.0; 2]; n(d + 0.3)];
            for _ in 0..70 {
                let t = r.u().powf(1.7) * d;
                let f0 = r.range(110.0, 620.0);
                let a = r.range(0.15, 0.8) * (1.0 - t / d * 0.7);
                let m =
                    modal(&mut r, p, f0, 0.2, &[(1.0, 1.0, 0.018), (2.1, 0.7, 0.011), (4.3, 0.4, 0.006)], (f0 * 5.0, 0.9, 0.012));
                let pan = r.n() * 0.7;
                add(&mut b, t, &m, a, pan);
            }
            b
        }
        "sand" => {
            let d = dur(1.4);
            let mut f = [Svf::default(); 4];
            let mut g = Svf::default();
            (0..n(d))
                .map(|i| {
                    let t = i as f32 / SR / d;
                    let e = (t / 0.25).min(1.0).powf(1.4) * (1.0 - t).powf(1.3);
                    // Single grains on top of the breath of air.
                    let gr = (g.run(r.n(), 900.0, 0.6).0 * 5.0).abs().powi(2).min(1.6);
                    [0, 1].map(|c| {
                        let v = f[c].run(r.n(), (2300.0 + 2600.0 * t) * p, 0.7).1;
                        f[c + 2].run(v, 6200.0 * p, 0.7).0 * e * (0.35 + 0.8 * gr)
                    })
                })
                .collect()
        }
        "gloop" => {
            let d = dur(0.36);
            let mut ph = 0.0;
            let mut f = Svf::default();
            mono(d, |t| {
                let q = t / d;
                ph += TAU * (210.0 + 90.0 * (q * 5.0).sin() + 520.0 * q * q) * p / SR;
                let v = (ph.sin() + 0.3 * (2.0 * ph).sin()) * (PI * q.powf(0.6)).sin().max(0.0).powf(1.4);
                f.run(v + r.n() * 0.03, 1700.0 * p, 1.6).0
            })
        }
        "neon" => {
            let d = dur(0.9);
            let mut f = Svf::default();
            let prof: Vec<(f32, f32)> = c.profile.clone();
            mono(d, |t| {
                // Without a profile the tube strikes three times, then hums.
                let on = if prof.is_empty() {
                    if (0.05..0.09).contains(&t) || (0.16..0.21).contains(&t) || t > 0.3 {
                        1.0
                    } else {
                        0.04
                    }
                } else {
                    prof.iter().rev().find(|x| x.0 <= t).map_or(0.0, |x| x.1)
                };
                let hum = (TAU * 100.0 * p * t).sin().signum() * 0.35
                    + (TAU * 200.0 * p * t).sin() * 0.4
                    + ((TAU * 50.0 * p * t).sin() * 9.0).sin() * 0.35;
                f.run(hum + r.n() * 0.25, 2100.0, 1.1).0 * on * (1.0 - t / d).powf(0.6)
            })
        }
        "pluck" => {
            // Karplus-Strong string.
            let d = dur(1.2);
            let period = SR / (523.25 * p);
            let m = period as usize;
            let fr = period - m as f32;
            let mut l: Vec<f32> = (0..m + 2).map(|_| r.n()).collect();
            let mean = l.iter().sum::<f32>() / l.len() as f32;
            l.iter_mut().for_each(|v| *v -= mean);
            let (mut i, mut last, mut lp) = (0usize, 0.0f32, Svf::default());
            let z = l.len();
            mono(d, |t| {
                let a = l[(i + z - m) % z];
                let b = l[(i + z - m - 1) % z];
                let x = a + (b - a) * (fr - 0.5).clamp(-0.5, 0.5);
                let y = (x * 0.55 + last * 0.45) * 0.9965;
                last = x;
                l[i] = y;
                i = (i + 1) % z;
                lp.run(y, 4200.0, 0.7).0 * (1.0 - t / d)
            })
        }
        "bass" => {
            let d = dur(0.5);
            let mut f = Svf::default();
            let mut ph = 0.0f32;
            mono(d, |t| {
                ph = (ph + 65.41 * p / SR).fract();
                let saw = ph * 2.0 - 1.0;
                let v = f.run(saw, 180.0 + 900.0 * (-t * 14.0).exp(), 1.3).0 * 0.8 + (TAU * ph).sin() * 0.7;
                v.tanh() * (t / 0.004).min(1.0) * ((d - t) / 0.05).clamp(0.0, 1.0) * (0.45 + 0.55 * (-t * 5.0).exp())
            })
        }
        "pad" | "braam" => {
            let horn = c.sound == "braam";
            let d = dur(if horn { 2.2 } else { 3.0 });
            let f0 = if horn { 65.41 } else { 261.63 } * p;
            let v: Vec<(f32, f32, f32)> = (0..if horn { 9 } else { 7 })
                .map(|i| {
                    let oct = if horn { [1.0, 1.0, 2.0][i % 3] } else { 1.0 };
                    (oct * (1.0 + r.n() * if horn { 0.006 } else { 0.0045 }), r.u(), r.n() * 0.8)
                })
                .collect();
            let mut ph: Vec<f32> = v.iter().map(|x| x.1).collect();
            let mut f = [Svf::default(); 4];
            (0..n(d))
                .map(|i| {
                    let t = i as f32 / SR;
                    let e = if horn {
                        (t / 0.05).min(1.0).powf(0.7) * (1.0 - t / d).powf(1.2)
                    } else {
                        (t / (d * 0.3)).min(1.0) * ((d - t) / (d * 0.35)).clamp(0.0, 1.0)
                    };
                    let mut o = [0.0f32; 2];
                    for (q, (k, _, pan)) in ph.iter_mut().zip(&v) {
                        *q = (*q + f0 * k / SR).fract();
                        let s = *q * 2.0 - 1.0;
                        o[0] += s * (1.0 - pan).min(1.0);
                        o[1] += s * (1.0 + pan).min(1.0);
                    }
                    let cut = if horn {
                        160.0 + 2300.0 * (t / 0.18).min(1.0) * (-t * 1.3).exp()
                    } else {
                        700.0 + 500.0 * (t * 0.9).sin()
                    };
                    [0, 1].map(|c| {
                        let x = f[c].run(o[c] * 0.22, cut, if horn { 1.1 } else { 0.7 }).0;
                        let x = f[c + 2].run(x, cut * 1.7, 0.7).0;
                        (if horn { (x * 3.2).tanh() } else { x }) * e
                    })
                })
                .collect()
        }
        "taiko" => {
            let (mut f, mut g) = (Svf::default(), Svf::default());
            let mut b = mono(1.3, |t| {
                let w = r.n();
                let skin = drop_phase(t, 128.0 * p, 65.41 * p, 22.0).sin() * env(t, 0.001, 0.26)
                    + 0.45 * (TAU * 65.41 * 1.59 * p * t).sin() * env(t, 0.001, 0.13)
                    + 0.3 * (TAU * 65.41 * 2.14 * p * t).sin() * env(t, 0.001, 0.08);
                let stick = f.run(w, 1500.0 * p, 1.0).1 * env(t, 0.0004, 0.01) * 0.9;
                let air = g.run(w, 240.0 * p, 0.7).0 * env(t, 0.002, 0.12);
                ((skin * 1.6 + stick + air) * 1.3).tanh()
            });
            widen(&mut b, 0.009);
            b
        }
        "kick" => mono(0.4, |t| {
            ((drop_phase(t, 190.0 * p, 47.0 * p, 38.0).sin() * env(t, 0.0006, 0.13) * 1.7 + r.n() * env(t, 0.0002, 0.002) * 0.4)
                * 1.3)
                .tanh()
        }),
        "snare" => {
            let mut f = Svf::default();
            mono(0.3, |t| {
                let w = r.n();
                ((TAU * 188.0 * p * t).sin() * env(t, 0.0005, 0.045) * 0.8
                    + f.run(w, 1500.0 * p, 0.6).2 * env(t, 0.0005, 0.07) * 0.7)
                    .tanh()
            })
        }
        "clap" => {
            let mut f = Svf::default();
            mono(0.32, |t| {
                let w = r.n();
                let e: f32 =
                    [0.0, 0.0105, 0.021].iter().map(|d| if t >= *d { env(t - d, 0.0003, 0.0038) } else { 0.0 }).sum::<f32>()
                        + if t > 0.03 { env(t - 0.03, 0.0005, 0.055) * 0.8 } else { 0.0 };
                f.run(w, 1250.0 * p, 1.3).1 * e
            })
        }
        "hat" => {
            let mut f = Svf::default();
            mono(0.09, |t| f.run(r.n(), 7800.0 * p, 0.8).2 * env(t, 0.0003, 0.016))
        }
        _ => vec![],
    }
}

/// A struck object: decaying sines plus a short burst of filtered noise for the
/// contact itself. `modes` are (frequency ratio, level, decay in seconds).
fn modal(r: &mut Rng, p: f32, f0: f32, len: f32, modes: &[(f32, f32, f32)], (nf, na, nd): (f32, f32, f32)) -> Buf {
    let m: Vec<(f32, f32, f32)> = modes
        .iter()
        .enumerate()
        .map(|(i, (k, a, d))| (f0 * p * k, a * if i == 0 { 1.0 } else { r.range(0.6, 1.4) }, *d))
        .collect();
    let mut f = Svf::default();
    mono(len, |t| {
        let ring: f32 = m.iter().filter(|x| x.0 < 20000.0).map(|(f, a, d)| (TAU * f * t).sin() * a * env(t, 0.0006, *d)).sum();
        ring + f.run(r.n(), nf * p.clamp(0.7, 1.4), 0.9).1 * env(t, 0.0003, nd) * na * 2.0
    })
}

/// Mix `s` into `b` at `t` seconds.
fn add(b: &mut Buf, t: f32, s: &Buf, gain: f32, pan: f32) {
    let o = (t.max(0.0) * SR) as usize;
    for (i, x) in s.iter().enumerate() {
        let Some(d) = b.get_mut(o + i) else { break };
        d[0] += x[0] * gain * (1.0 - pan).min(1.0);
        d[1] += x[1] * gain * (1.0 + pan).min(1.0);
    }
}

/// Friction sound of a writing tool. Loudness and brightness follow pen speed,
/// the grain of the surface modulates it, and each touch-down makes a tap.
fn pen(tool: &str, prof: &[(f32, f32)], p: f32, r: &mut Rng, taps: bool) -> Buf {
    //          centre  span   q    grain  tap   body
    let (fc, span, q, grain, tap, body) = match tool {
        "pen" => (2300.0, 2300.0, 0.7, 0.35, 0.35, 0.18),
        "marker" => (1250.0, 1700.0, 0.9, 0.25, 0.5, 0.3),
        "chalk" => (2700.0, 2700.0, 1.1, 0.8, 1.0, 0.4),
        _ => (3000.0, 3300.0, 0.6, 0.65, 0.4, 0.22),
    };
    let end = prof.last().map(|x| x.0).unwrap_or(0.0) + 0.12;
    let mut out = Vec::with_capacity(n(end));
    let (mut f1, mut f2, mut f3, mut g, mut lp) =
        (Svf::default(), Svf::default(), Svf::default(), Svf::default(), Svf::default());
    let (mut i, mut amp, mut since) = (0usize, 0.0f32, 1.0f32);
    let (mut tap_t, mut tap_a, mut sq) = (1.0f32, 0.0f32, 0.0f32);
    let mut down = false;
    for s in 0..n(end) {
        let t = s as f32 / SR;
        while i + 1 < prof.len() && prof[i + 1].0 <= t {
            i += 1;
        }
        let v = if t > prof.last().map_or(0.0, |x| x.0) || t < prof[0].0 {
            0.0
        } else if i + 1 < prof.len() {
            let (a, b) = (prof[i], prof[i + 1]);
            a.1 + (b.1 - a.1) * ((t - a.0) / (b.0 - a.0).max(1e-5)).clamp(0.0, 1.0)
        } else {
            prof[i].1
        };
        let on = v > 0.04;
        if on && !down && since > 0.018 {
            tap_t = 0.0;
            tap_a = r.range(0.6, 1.0);
        }
        down = on;
        since = if on { 0.0 } else { since + 1.0 / SR };
        // Fast attack, slightly slower release: friction starts abruptly.
        let k = if v > amp { 0.004 } else { 0.0016 };
        amp += (v - amp) * k;
        let w = r.n();
        let gr = g.run(r.n(), 60.0 + 420.0 * amp, 0.8).0 * 3.2;
        let tex = (1.0 - grain + grain * (0.55 + gr).clamp(0.0, 1.8)).max(0.0);
        let c = (fc + span * amp) * p;
        let hiss = f1.run(w, c, q).1 + f2.run(w, c * 1.6, 0.8).1 * 0.3;
        let hiss = lp.run(hiss, c * 1.25, 0.7).0 * 1.3;
        let low = f3.run(w, 330.0 * p, 1.4).1 * body;
        let mut o = (hiss + low) * amp.powf(1.25) * tex;
        if tool == "marker" || tool == "chalk" {
            // Stick-slip squeak that only appears at higher speeds.
            sq += TAU * (1500.0 + 900.0 * amp) * p / SR;
            o += sq.sin() * (amp - 0.62).max(0.0) * (0.55 + gr).max(0.0) * if tool == "chalk" { 0.1 } else { 0.05 };
        }
        if taps && tap_t < 0.06 {
            o += ((TAU * 190.0 * p * tap_t).sin() * env(tap_t, 0.0006, 0.009) + w * env(tap_t, 0.0002, 0.0016) * 0.7)
                * tap
                * tap_a;
        }
        tap_t += 1.0 / SR;
        out.push([o, o]);
    }
    out
}

/// Small Haas-style decorrelation to make mono hits feel wide, lows untouched.
fn widen(b: &mut Buf, delay: f32) {
    let d = n(delay);
    let src: Vec<f32> = b.iter().map(|x| x[0]).collect();
    let mut f = Svf::default();
    for i in 0..b.len() {
        let x = if i >= d { src[i - d] } else { 0.0 };
        let h = f.run(x, 900.0, 0.7).2 * 0.35;
        b[i] = [src[i] + h, src[i] - h];
    }
}

/// Perceived level of each sound relative to a full-scale peak.
fn level(s: &str) -> f32 {
    match s {
        "impact" => 0.85,
        "hit" => 0.62,
        "thud" => 0.6,
        "stomp" => 0.75,
        "sub" => 0.6,
        "kick" => 0.7,
        "whoosh" => 0.34,
        "swish" => 0.24,
        "pop" => 0.42,
        "bubble" => 0.36,
        "click" => 0.35,
        "key" => 0.42,
        "typewriter" => 0.42,
        "tick" => 0.22,
        "snap" => 0.42,
        "ding" => 0.26,
        "sparkle" => 0.2,
        "riser" => 0.36,
        "glitch" => 0.24,
        "shutter" => 0.42,
        "scratch" => 0.3,
        "pencil" => 0.4,
        "pen" => 0.3,
        "marker" => 0.36,
        "chalk" => 0.42,
        "snare" => 0.45,
        "clap" => 0.45,
        "hat" => 0.16,
        "taiko" => 0.8,
        "wood" => 0.4,
        "glass" => 0.24,
        "metal" => 0.26,
        "stone" => 0.5,
        "plastic" => 0.36,
        "rubber" => 0.42,
        "ceramic" => 0.3,
        "coin" => 0.18,
        "shatter" => 0.5,
        "crumble" => 0.55,
        "flap" => 0.34,
        "stamp" => 0.62,
        "neon" => 0.2,
        "sand" => 0.26,
        "gloop" => 0.36,
        "spacebar" => 0.5,
        "blip" => 0.2,
        "marimba" => 0.4,
        "kalimba" => 0.34,
        "pluck" => 0.32,
        "musicbox" => 0.26,
        "bass" => 0.42,
        "pad" => 0.14,
        "braam" => 0.6,
        _ => 0.5,
    }
}

/// Decode any audio (or a video's soundtrack) to 48 kHz stereo.
pub fn decode(path: &str) -> Result<Buf, String> {
    let o = std::process::Command::new(crate::media::ffmpeg())
        .args(["-v", "error", "-nostdin", "-i", path, "-vn", "-ac", "2", "-ar", "48000", "-f", "f32le", "-"])
        .output()
        .map_err(|e| format!("cannot start ffmpeg: {e}"))?;
    if o.stdout.is_empty() {
        return Err(format!("cannot read audio from '{path}': {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(o.stdout
        .chunks_exact(8)
        .map(|c| [f32::from_le_bytes([c[0], c[1], c[2], c[3]]), f32::from_le_bytes([c[4], c[5], c[6], c[7]])])
        .collect())
}

pub fn mix(cues: &[Cue], duration: f32, volume: f32) -> Result<Buf, String> {
    let len = n(duration);
    let mut files: HashMap<&str, Arc<Buf>> = HashMap::new();
    for c in cues.iter().filter(|c| c.sound == "file") {
        let s = c.src.as_deref().ok_or("audio file cue without a source")?;
        if !files.contains_key(s) {
            files.insert(s, Arc::new(decode(s)?));
        }
    }
    let known = |s: &str| SOUNDS.iter().any(|x| x.0 == s);
    if let Some(c) = cues.iter().find(|c| c.sound != "file" && !known(&c.sound)) {
        return Err(format!(
            "unknown sound '{}'. Available: {}",
            c.sound,
            SOUNDS.iter().map(|s| s.0).collect::<Vec<_>>().join(", ")
        ));
    }
    let bufs: Vec<Option<Buf>> = cues
        .par_iter()
        .map(|c| {
            if c.sound == "file" {
                return None;
            }
            let mut b = synth(c);
            let pk = b.iter().flat_map(|x| x.iter()).fold(0.0f32, |a, v| a.max(v.abs())).max(1e-6);
            let k = level(&c.sound) / pk;
            // Fade the last milliseconds: a tail cut mid-swing is an audible click.
            let (len, fade) = (b.len(), n(0.03).min(b.len() / 3).max(1));
            for (i, x) in b.iter_mut().enumerate() {
                let g = k * ((len - 1 - i) as f32 / fade as f32).min(1.0);
                x[0] *= g;
                x[1] *= g;
            }
            Some(b)
        })
        .collect();

    let mut dry = vec![[0.0f32; 2]; len];
    let mut send = vec![[0.0f32; 2]; len];
    for (c, b) in cues.iter().zip(&bufs) {
        let Some(b) = b else { continue };
        let at = (c.t * SR).round() as i64;
        let ang = (c.pan.clamp(-1.0, 1.0) + 1.0) * PI / 4.0;
        let g = [ang.cos() * std::f32::consts::SQRT_2 * c.gain, ang.sin() * std::f32::consts::SQRT_2 * c.gain];
        for (i, x) in b.iter().enumerate() {
            let j = at + i as i64;
            if j < 0 {
                continue;
            }
            let Some(d) = dry.get_mut(j as usize) else { break };
            let v = [x[0] * g[0], x[1] * g[1]];
            d[0] += v[0];
            d[1] += v[1];
            if c.reverb > 0.0 {
                let s = &mut send[j as usize];
                s[0] += v[0] * c.reverb;
                s[1] += v[1] * c.reverb;
            }
        }
    }
    if cues.iter().any(|c| c.reverb > 0.0) {
        reverb(&send, &mut dry);
    }

    // Sidechain follower so music makes room for effects.
    let mut follow = vec![0.0f32; len];
    let mut e = 0.0f32;
    for (f, d) in follow.iter_mut().zip(&dry) {
        let x = d[0].abs().max(d[1].abs()).min(1.0);
        e += (x - e) * if x > e { 0.01 } else { 0.00012 };
        *f = (e * 2.0).min(1.0);
    }
    for c in cues.iter().filter(|c| c.sound == "file") {
        let b = &files[c.src.as_deref().unwrap()];
        let start = n(c.t.max(0.0)).saturating_sub(1);
        let off = (c.offset * SR) as usize;
        let total = if c.dur > 0.0 { n(c.dur) } else { len.saturating_sub(start) };
        let natural = b.len().saturating_sub(off);
        let total = if c.looped { total } else { total.min(natural) }.min(len.saturating_sub(start));
        for i in 0..total {
            let mut j = off + i;
            if c.looped && !b.is_empty() {
                j %= b.len();
            }
            let Some(x) = b.get(j) else { break };
            let t = i as f32 / SR;
            let mut g = c.gain * (1.0 - c.duck * follow[start + i]);
            if c.fade_in > 0.0 {
                g *= (t / c.fade_in).min(1.0);
            }
            if c.fade_out > 0.0 {
                g *= ((total - i) as f32 / SR / c.fade_out).min(1.0);
            }
            dry[start + i][0] += x[0] * g;
            dry[start + i][1] += x[1] * g;
        }
    }
    limit(&mut dry, volume);
    Ok(dry)
}

/// Freeverb-style reverb, added to `out`.
fn reverb(input: &Buf, out: &mut Buf) {
    const COMB: [usize; 8] = [1215, 1293, 1390, 1476, 1548, 1623, 1695, 1760];
    const ALL: [usize; 4] = [605, 480, 371, 245];
    for ch in 0..2 {
        let sp = ch * 25;
        let mut combs: Vec<(Vec<f32>, usize, f32)> = COMB.iter().map(|c| (vec![0.0; c + sp], 0, 0.0)).collect();
        let mut alls: Vec<(Vec<f32>, usize)> = ALL.iter().map(|c| (vec![0.0; c + sp], 0)).collect();
        let mut hp = Svf::default();
        for (i, o) in out.iter_mut().zip(input).map(|(o, i)| (i, o)) {
            let x = hp.run((i[0] + i[1]) * 0.5, 170.0, 0.7).2 * 0.055;
            let mut s = 0.0;
            for (b, p, lp) in &mut combs {
                let y = b[*p];
                *lp = y * 0.72 + *lp * 0.28;
                b[*p] = x + *lp * 0.80;
                *p = (*p + 1) % b.len();
                s += y;
            }
            for (b, p) in &mut alls {
                let y = b[*p];
                b[*p] = s + y * 0.5;
                s = y - s;
                *p = (*p + 1) % b.len();
            }
            o[ch] += s * 1.6;
        }
    }
}

/// Look-ahead peak limiter with a ceiling of about -1 dBFS.
fn limit(b: &mut Buf, volume: f32) {
    const CEIL: f32 = 0.89;
    let look = n(0.004);
    let need: Vec<f32> = b
        .iter()
        .map(|x| {
            let p = x[0].abs().max(x[1].abs()) * volume;
            if p > CEIL {
                CEIL / p
            } else {
                1.0
            }
        })
        .collect();
    // Sliding-window minimum of the gain we will need.
    let mut dq: std::collections::VecDeque<usize> = Default::default();
    let mut g = 1.0f32;
    let mut next = 0;
    for i in 0..b.len() {
        while next < need.len() && next <= i + look {
            while dq.back().is_some_and(|j| need[*j] >= need[next]) {
                dq.pop_back();
            }
            dq.push_back(next);
            next += 1;
        }
        while dq.front().is_some_and(|j| *j < i) {
            dq.pop_front();
        }
        let m = need[*dq.front().unwrap()];
        g += (m - g) * if m < g { 0.03 } else { 0.0003 };
        for c in 0..2 {
            b[i][c] = (b[i][c] * volume * g).clamp(-0.98, 0.98);
        }
    }
}

pub fn write_wav(path: &str, b: &Buf) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bytes = (b.len() * 4) as u32;
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt ")?;
    f.write_all(&16u32.to_le_bytes())?;
    for v in [1u16, 2] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(&48000u32.to_le_bytes())?;
    f.write_all(&192000u32.to_le_bytes())?;
    for v in [4u16, 16] {
        f.write_all(&v.to_le_bytes())?;
    }
    f.write_all(b"data")?;
    f.write_all(&bytes.to_le_bytes())?;
    let mut r = Rng::new(9);
    for x in b {
        for v in x {
            let d = (r.u() - r.u()) * if *v == 0.0 { 0.0 } else { 1.0 };
            f.write_all(&((v * 32767.0 + d).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes())?;
        }
    }
    f.flush()
}
