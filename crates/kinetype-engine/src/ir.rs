//! Scene description ("IR"). Python builds this once; the engine renders it with
//! no further calls into Python. All lengths are in design units: the short side
//! of the frame is always 1080 units, the origin is the centre, y points down.
use serde::Deserialize;

fn one() -> f32 {
    1.0
}
fn yes() -> bool {
    true
}

pub type Rgba = [f32; 4];

#[derive(Deserialize, Clone)]
pub struct Scene {
    pub w: u32,
    pub h: u32,
    pub fps: f32,
    pub duration: f32,
    /// Easing lookup tables, sampled uniformly on [0, 1].
    pub eases: Vec<Vec<f32>>,
    pub shots: Vec<Shot>,
    #[serde(default)]
    pub transitions: Vec<Transition>,
    #[serde(default)]
    pub post: Vec<Fx>,
    /// Shutter as a fraction of the frame interval (0.5 = 180 degrees).
    #[serde(default)]
    pub shutter: f32,
    #[serde(default)]
    pub blur_samples: u32,
    #[serde(default)]
    pub transparent: bool,
    #[serde(default)]
    pub audio: Vec<Cue>,
    #[serde(default = "one")]
    pub volume: f32,
}

#[derive(Deserialize, Clone)]
pub struct Shot {
    pub start: f32,
    pub end: f32,
    pub layers: Vec<Layer>,
    #[serde(default)]
    pub camera: Vec<Track>,
}

#[derive(Deserialize, Clone)]
pub struct Transition {
    pub kind: String,
    pub t: f32,
    pub d: f32,
    pub ease: usize,
    #[serde(default)]
    pub angle: f32,
    #[serde(default)]
    pub color: Option<Rgba>,
    #[serde(default)]
    pub n: f32,
}

#[derive(Deserialize, Clone)]
pub struct Fx {
    pub kind: String,
    #[serde(default)]
    pub t: f32,
    pub d: Option<f32>,
    #[serde(default = "one")]
    pub amount: f32,
    #[serde(default)]
    pub color: Option<Rgba>,
    #[serde(default)]
    pub freq: f32,
    /// Origin of local effects such as sparks.
    #[serde(default)]
    pub pos: [f32; 2],
}

#[derive(Deserialize, Clone)]
pub struct Layer {
    pub start: f32,
    pub end: f32,
    pub kind: Kind,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub pos: [f32; 2],
    #[serde(default = "one")]
    pub scale: f32,
    #[serde(default)]
    pub rot: f32,
    #[serde(default = "one")]
    pub opacity: f32,
    /// How strongly the camera moves this layer. 0 pins it to the frame.
    #[serde(default = "one")]
    pub parallax: f32,
    #[serde(default)]
    pub blend: String,
    #[serde(default)]
    pub style: Style,
    /// Time windows in which glyphs are clipped to their line box.
    #[serde(default)]
    pub clips: Vec<[f32; 2]>,
}

#[derive(Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Kind {
    Text(TextSpec),
    Shape(ShapeSpec),
    Media(MediaSpec),
    Bg(BgSpec),
    Pieces { text: TextSpec, pieces: Vec<Piece> },
    Morph { a: TextSpec, b: TextSpec, from: Rgba, to: Rgba },
}

#[derive(Deserialize, Clone, Default)]
pub struct Style {
    pub fill: Option<Fill>,
    pub stroke: Option<StrokeSpec>,
    pub shadow: Option<Shadow>,
    pub glow: Option<Glow>,
    pub extrude: Option<Extrude>,
    pub echo: Option<Echo>,
    #[serde(default)]
    pub dust: Dust,
}

/// Wind for `Prop::Dust`.
#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Dust {
    pub dx: f32,
    pub dy: f32,
    pub size: f32,
    pub seed: u32,
}
impl Default for Dust {
    fn default() -> Dust {
        Dust { dx: 1.0, dy: -0.35, size: 2.6, seed: 1 }
    }
}

/// A fragment of a text, see `physics::fracture`.
#[derive(Deserialize, Clone)]
pub struct Piece {
    pub polys: Vec<Vec<[f32; 2]>>,
    pub center: [f32; 2],
    #[serde(default)]
    pub emoji: Option<usize>,
}

#[derive(Deserialize, Clone)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Fill {
    Solid { color: Rgba },
    Linear { angle: f32, stops: Vec<(f32, Rgba)> },
    Media { media: MediaSpec },
    None,
}

#[derive(Deserialize, Clone)]
pub struct StrokeSpec {
    pub width: f32,
    pub color: Rgba,
}
#[derive(Deserialize, Clone)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    pub blur: f32,
    pub color: Rgba,
}
#[derive(Deserialize, Clone)]
pub struct Glow {
    pub radius: f32,
    pub strength: f32,
    pub color: Option<Rgba>,
}
#[derive(Deserialize, Clone)]
pub struct Extrude {
    pub dx: f32,
    pub dy: f32,
    pub color: Rgba,
}
#[derive(Deserialize, Clone)]
pub struct Echo {
    pub count: u32,
    pub dt: f32,
    pub decay: f32,
}

#[derive(Deserialize, Clone)]
pub struct TextSpec {
    pub text: String,
    pub font: String,
    pub size: f32,
    #[serde(default)]
    pub weight: Option<f32>,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub spacing: f32,
    /// Extra space between words.
    #[serde(default)]
    pub word_spacing: f32,
    #[serde(default = "one")]
    pub line_height: f32,
    /// 0 = left, 0.5 = centre, 1 = right.
    #[serde(default)]
    pub align: f32,
    #[serde(default)]
    pub max_width: Option<f32>,
    /// Colour font for emoji; the bundled Noto Color Emoji by default.
    #[serde(default)]
    pub emoji: Option<String>,
    /// Optional time-varying content: (absolute time, text).
    #[serde(default)]
    pub frames: Vec<(f32, String)>,
}

#[derive(Deserialize, Clone)]
pub struct ShapeSpec {
    /// Path as [cmd, args...]: 0 move, 1 line, 2 cubic, 3 close.
    pub path: Vec<Vec<f32>>,
}

#[derive(Deserialize, Clone)]
pub struct MediaSpec {
    pub src: String,
    pub video: bool,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub contain: bool,
    #[serde(default)]
    pub radius: f32,
    #[serde(default)]
    pub blur: f32,
    #[serde(default)]
    pub dim: f32,
    #[serde(default)]
    pub grayscale: f32,
    #[serde(default)]
    pub tint: Option<Rgba>,
    /// Seconds into the source at layer start.
    #[serde(default)]
    pub offset: f32,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default = "yes")]
    pub looped: bool,
}

#[derive(Deserialize, Clone)]
pub struct BgSpec {
    pub name: String,
    pub colors: Vec<Rgba>,
    #[serde(default)]
    pub angle: f32,
    #[serde(default = "one")]
    pub amount: f32,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default = "one")]
    pub size: f32,
    #[serde(default)]
    pub seed: u32,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "snake_case")]
pub enum Prop {
    X,
    Y,
    Scale,
    ScaleX,
    ScaleY,
    Rot,
    RotX,
    RotY,
    Skew,
    Opacity,
    Blur,
    Weight,
    Color,
    Write,
    Scramble,
    Trim,
    TrimStart,
    Fill,
    Tracking,
    Chroma,
    Glow,
    /// Progress of blowing away as dust, 0..1.
    Dust,
    /// How strongly neighbouring shapes melt together, in units.
    Goo,
    Morph,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    All,
    Line,
    Word,
    Char,
}

#[derive(Deserialize, Clone)]
pub struct Osc {
    pub freq: f32,
    /// Phase step per unit, in turns.
    #[serde(default)]
    pub phase: f32,
    #[serde(default)]
    pub noise: bool,
}

#[derive(Deserialize, Clone)]
pub struct Track {
    pub p: Prop,
    pub u: Unit,
    pub t: f32,
    pub d: f32,
    /// Per-unit delay; `null` means the unit is not affected.
    #[serde(default)]
    pub delays: Option<Vec<Option<f32>>>,
    /// The track moves this unit alone (cheaper than a list of delays).
    #[serde(default)]
    pub only: Option<usize>,
    /// Per-unit duration override.
    #[serde(default)]
    pub durs: Option<Vec<f32>>,
    /// Keys: (position 0..1, value, easing index for the segment that starts here).
    pub k: Vec<(f32, f32, usize)>,
    #[serde(default = "yes")]
    pub pre: bool,
    #[serde(default = "yes")]
    pub post: bool,
    #[serde(default)]
    pub anchor: Option<[f32; 2]>,
    #[serde(default)]
    pub from: Option<Rgba>,
    #[serde(default)]
    pub to: Option<Rgba>,
    #[serde(default)]
    pub osc: Option<Osc>,
    /// The track stops contributing at this absolute time.
    #[serde(default)]
    pub until: Option<f32>,
    /// The track is ignored before this absolute time, even with `pre`.
    #[serde(default)]
    pub since: Option<f32>,
}

impl Track {
    /// Value for unit `i` at absolute time `t`, or `None` when inactive.
    pub fn value(&self, i: usize, t: f32, eases: &[Vec<f32>]) -> Option<f32> {
        if self.until.is_some_and(|u| t >= u - 1e-5) || self.since.is_some_and(|s| t < s - 1e-5) {
            return None;
        }
        let delay = match &self.delays {
            Some(d) => (*d.get(i)?)?,
            None => 0.0,
        };
        let d = self.durs.as_ref().and_then(|v| v.get(i).copied()).unwrap_or(self.d);
        let local = t - self.t - delay;
        if local < 0.0 && !self.pre {
            return None;
        }
        if local > d && !self.post {
            return None;
        }
        let p = if d <= 1e-6 {
            if local >= -1e-5 {
                1.0
            } else {
                0.0
            }
        } else {
            (local / d).clamp(0.0, 1.0)
        };
        let v = self.sample(p, eases);
        Some(match &self.osc {
            None => v,
            Some(o) => {
                let ph = o.phase * i as f32;
                let s = if o.noise {
                    noise1(t * o.freq + ph * 57.3 + i as f32 * 17.17, self.p as u32 + 1)
                } else {
                    ((t * o.freq + ph) * std::f32::consts::TAU).sin()
                };
                v * s
            }
        })
    }

    fn sample(&self, p: f32, eases: &[Vec<f32>]) -> f32 {
        let k = &self.k;
        if k.is_empty() {
            return 0.0;
        }
        if p <= k[0].0 {
            return k[0].1;
        }
        // Baked physics has hundreds of keys, so search instead of scanning.
        let j = k.partition_point(|x| x.0 < p);
        if j < k.len() {
            let (a, b) = (&k[j - 1], &k[j]);
            {
                let span = b.0 - a.0;
                let q = if span <= 1e-6 { 1.0 } else { (p - a.0) / span };
                return a.1 + (b.1 - a.1) * ease(eases.get(a.2), q);
            }
        }
        k[k.len() - 1].1
    }
}

pub fn ease(lut: Option<&Vec<f32>>, p: f32) -> f32 {
    match lut {
        Some(l) if l.len() > 1 => {
            let x = p.clamp(0.0, 1.0) * (l.len() - 1) as f32;
            let i = (x as usize).min(l.len() - 2);
            l[i] + (l[i + 1] - l[i]) * (x - i as f32)
        }
        _ => p,
    }
}

#[inline]
pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
/// Deterministic pseudo-random number in [0, 1).
#[inline]
pub fn rnd(a: u32, b: u32) -> f32 {
    (hash(a.wrapping_mul(0x9E3779B1) ^ hash(b.wrapping_add(0x51ED27))) >> 8) as f32 / (1u32 << 24) as f32
}
/// Smooth 1-D value noise in [-1, 1].
pub fn noise1(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = rnd(i as i32 as u32, seed);
    let b = rnd((i as i32).wrapping_add(1) as u32, seed);
    (a + (b - a) * f * f * (3.0 - 2.0 * f)) * 2.0 - 1.0
}

#[derive(Deserialize, Clone)]
pub struct Cue {
    pub sound: String,
    pub t: f32,
    #[serde(default = "one")]
    pub gain: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default = "one")]
    pub pitch: f32,
    #[serde(default)]
    pub dur: f32,
    #[serde(default)]
    pub reverb: f32,
    #[serde(default)]
    pub seed: u32,
    /// The pitch is musical and must not drift.
    #[serde(default)]
    pub tuned: bool,
    /// Pen speed profile for handwriting: (seconds from cue start, speed 0..1).
    #[serde(default)]
    pub profile: Vec<(f32, f32)>,
    /// Source file for `sound == "file"`.
    #[serde(default)]
    pub src: Option<String>,
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub fade_in: f32,
    #[serde(default)]
    pub fade_out: f32,
    #[serde(default)]
    pub looped: bool,
    /// Amount by which other sounds push this one down (0..1).
    #[serde(default)]
    pub duck: f32,
}
