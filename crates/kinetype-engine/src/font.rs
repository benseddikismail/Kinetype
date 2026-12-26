//! Font lookup, shaping (HarfBuzz-compatible), bidi and line layout.
use crate::emoji::{is_emoji, ColorGlyph};
use crate::ir::TextSpec;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use tiny_skia::{Path, PathBuilder, Transform};
use ttf_parser::{Face, GlyphId, Tag};
use unicode_segmentation::UnicodeSegmentation;

/// Outlines are stored at this many units per em, y down.
pub const EM: f32 = 1000.0;
const WGHT: Tag = Tag::from_bytes(b"wght");

pub struct Outline {
    pub path: Option<Path>,
    pub adv: f32,
    /// Set for colour glyphs; `path` is then the frame of the picture.
    pub color: Option<Arc<ColorGlyph>>,
}

pub struct Font {
    data: &'static [u8],
    index: u32,
    pub family: String,
    upem: f32,
    pub cap: f32,
    pub asc: f32,
    pub desc: f32,
    pub wght: Option<(f32, f32)>,
    /// The font holds colour glyphs.
    pub is_color: bool,
    outlines: RwLock<HashMap<(u16, u16), Arc<Outline>>>,
    pub pens: RwLock<HashMap<(u16, u16), Arc<crate::pen::Pen>>>,
}

impl Font {
    fn new(data: &'static [u8], index: u32, family: String) -> Result<Self, String> {
        let f = Face::parse(data, index).map_err(|e| format!("cannot parse font '{family}': {e}"))?;
        let upem = f.units_per_em() as f32;
        let k = EM / upem;
        let wght = f.variation_axes().into_iter().find(|a| a.tag == WGHT).map(|a| (a.min_value, a.max_value));
        let cap = f
            .capital_height()
            .filter(|c| *c > 0)
            .map(|c| c as f32)
            .or_else(|| f.glyph_index('H').and_then(|g| f.glyph_bounding_box(g)).map(|b| b.y_max as f32))
            .unwrap_or(upem * 0.7);
        Ok(Font {
            asc: f.ascender() as f32 * k,
            desc: -(f.descender() as f32) * k,
            cap: cap * k,
            data,
            index,
            family,
            upem,
            wght,
            is_color: {
                let t = f.tables();
                t.colr.is_some() || t.sbix.is_some() || t.cbdt.is_some()
            },
            outlines: Default::default(),
            pens: Default::default(),
        })
    }

    pub fn clamp_weight(&self, w: f32) -> u16 {
        match self.wght {
            // Weight is quantised so animated weights still hit the outline cache.
            Some((lo, hi)) => ((w.clamp(lo, hi) / 4.0).round() * 4.0) as u16,
            None => 0,
        }
    }

    fn face(&self, weight: u16) -> Face<'static> {
        let mut f = Face::parse(self.data, self.index).unwrap();
        if weight > 0 {
            f.set_variation(WGHT, weight as f32);
        }
        f
    }

    pub fn outline(&self, gid: u16, weight: u16) -> Arc<Outline> {
        if let Some(o) = self.outlines.read().unwrap().get(&(gid, weight)) {
            return o.clone();
        }
        let f = self.face(weight);
        let k = EM / self.upem;
        let mut b = Builder { b: PathBuilder::new(), k };
        f.outline_glyph(GlyphId(gid), &mut b);
        let color = if self.is_color { ColorGlyph::new(&f, gid).map(Arc::new) } else { None };
        let path = match &color {
            Some(c) => Some(PathBuilder::from_rect(c.area)),
            None => b.b.finish(),
        };
        let o = Arc::new(Outline { path, color, adv: f.glyph_hor_advance(GlyphId(gid)).unwrap_or(0) as f32 * k });
        self.outlines.write().unwrap().insert((gid, weight), o.clone());
        o
    }

    pub fn glyph_for(&self, c: char) -> Option<u16> {
        self.face(0).glyph_index(c).map(|g| g.0).filter(|g| *g != 0)
    }
}

struct Builder {
    b: PathBuilder,
    k: f32,
}
impl ttf_parser::OutlineBuilder for Builder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.b.move_to(x * self.k, -y * self.k)
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.b.line_to(x * self.k, -y * self.k)
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        let k = self.k;
        self.b.quad_to(a * k, -b * k, x * k, -y * k)
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        let k = self.k;
        self.b.cubic_to(a * k, -b * k, c * k, -d * k, x * k, -y * k)
    }
    fn close(&mut self) {
        self.b.close()
    }
}

/// Font registry. Font bytes are leaked on purpose: each file is loaded at most
/// once per process and is needed until exit, and `'static` faces keep lifetimes
/// out of the whole renderer.
pub struct Fonts {
    bundled: PathBuf,
    db: Mutex<fontdb::Database>,
    system_loaded: Mutex<bool>,
    cache: Mutex<HashMap<String, Arc<Font>>>,
}

static FONTS: OnceLock<Fonts> = OnceLock::new();

pub fn init(dir: PathBuf) {
    FONTS.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_fonts_dir(&dir);
        Fonts { bundled: dir, db: Mutex::new(db), system_loaded: Mutex::new(false), cache: Default::default() }
    });
}
pub fn fonts() -> &'static Fonts {
    FONTS.get().expect("font directory not initialised")
}

/// The bundled colour font.
pub const EMOJI: &str = "Noto Color Emoji";

const FALLBACKS: &[&str] = &[
    "Cairo",
    "Inter",
    EMOJI,
    "Noto Sans",
    "Arial Unicode MS",
    "Hiragino Sans",
    "PingFang SC",
    "Apple SD Gothic Neo",
    "Apple Symbols",
    "Noto Sans CJK SC",
    "Noto Sans Devanagari",
    "Kohinoor Devanagari",
    "Microsoft YaHei",
    "Segoe UI Symbol",
    "DejaVu Sans",
];

impl Fonts {
    pub fn families(&self, system: bool) -> Vec<String> {
        if system {
            self.load_system();
        }
        let db = self.db.lock().unwrap();
        let mut v: Vec<String> = db
            .faces()
            .filter(|f| system || matches!(&f.source, fontdb::Source::File(p) if p.starts_with(&self.bundled)))
            .filter_map(|f| f.families.first().map(|x| x.0.clone()))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    fn load_system(&self) {
        let mut l = self.system_loaded.lock().unwrap();
        if !*l {
            self.db.lock().unwrap().load_system_fonts();
            *l = true;
        }
    }

    pub fn get(&self, name: &str, weight: f32, italic: bool) -> Result<Arc<Font>, String> {
        let key = format!("{name}|{weight}|{italic}");
        if let Some(f) = self.cache.lock().unwrap().get(&key) {
            return Ok(f.clone());
        }
        let lower = name.to_lowercase();
        let font = if [".ttf", ".otf", ".ttc"].iter().any(|e| lower.ends_with(e)) {
            self.open(
                &format!("file:{name}"),
                || std::fs::read(name).map(|d| (d, 0)).map_err(|e| format!("cannot read font file '{name}': {e}")),
                name,
            )?
        } else {
            match self.query(name, weight, italic) {
                Some(f) => f?,
                None => {
                    self.load_system();
                    self.query(name, weight, italic).unwrap_or_else(|| {
                        let all = self.families(true);
                        let near: Vec<_> = all
                            .iter()
                            .filter(|f| {
                                let f = f.to_lowercase();
                                f.contains(&lower) || lower.contains(&f) || f.get(..3) == lower.get(..3)
                            })
                            .take(6)
                            .cloned()
                            .collect();
                        Err(format!(
                            "font '{name}' not found. {}Pass a font file path, or run `kinetype fonts` to list fonts.",
                            if near.is_empty() { String::new() } else { format!("Similar: {}. ", near.join(", ")) }
                        ))
                    })?
                }
            }
        };
        self.cache.lock().unwrap().insert(key, font.clone());
        Ok(font)
    }

    fn query(&self, name: &str, weight: f32, italic: bool) -> Option<Result<Arc<Font>, String>> {
        let (id, data, index) = {
            let db = self.db.lock().unwrap();
            // Family names are matched case-insensitively and ignoring spaces.
            let norm = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
            let want = norm(name);
            let fam = db.faces().flat_map(|f| &f.families).find(|f| norm(&f.0) == want)?.0.clone();
            let id = db.query(&fontdb::Query {
                families: &[fontdb::Family::Name(&fam)],
                weight: fontdb::Weight(weight as u16),
                stretch: fontdb::Stretch::Normal,
                style: if italic { fontdb::Style::Italic } else { fontdb::Style::Normal },
            })?;
            let (d, i) = db.with_face_data(id, |d, i| (d.to_vec(), i))?;
            (id, d, i)
        };
        Some(self.open(&format!("id:{id:?}"), move || Ok((data, index)), name))
    }

    fn open(&self, key: &str, load: impl FnOnce() -> Result<(Vec<u8>, u32), String>, name: &str) -> Result<Arc<Font>, String> {
        if let Some(f) = self.cache.lock().unwrap().get(key) {
            return Ok(f.clone());
        }
        let (d, i) = load()?;
        let f = Arc::new(Font::new(Box::leak(d.into_boxed_slice()), i, name.to_string())?);
        self.cache.lock().unwrap().insert(key.to_string(), f.clone());
        Ok(f)
    }
}

pub struct Glyph {
    pub font: Arc<Font>,
    pub gid: u16,
    pub weight: u16,
    /// Pen origin of the glyph (baseline), in units, relative to the text centre.
    pub x: f32,
    pub y: f32,
    pub adv: f32,
    pub size: f32,
    pub ch: usize,
    pub word: usize,
    pub line: usize,
    pub byte: usize,
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}
impl Rect {
    pub const EMPTY: Rect = Rect { x0: f32::MAX, y0: f32::MAX, x1: f32::MIN, y1: f32::MIN };
    pub fn join(&mut self, o: Rect) {
        self.x0 = self.x0.min(o.x0);
        self.y0 = self.y0.min(o.y0);
        self.x1 = self.x1.max(o.x1);
        self.y1 = self.y1.max(o.y1);
    }
    pub fn at(&self, a: [f32; 2]) -> (f32, f32) {
        (self.x0 + (self.x1 - self.x0) * a[0], self.y0 + (self.y1 - self.y0) * a[1])
    }
}

pub struct Layout {
    pub glyphs: Vec<Glyph>,
    pub chars: Vec<Rect>,
    pub words: Vec<Rect>,
    pub lines: Vec<Rect>,
    /// Metric box: cap top of the first line to baseline of the last.
    pub bbox: Rect,
    /// Box around the drawn outlines.
    pub ink: Rect,
    pub word_text: Vec<String>,
    pub char_text: Vec<String>,
    pub align: f32,
    pub asc: f32,
    pub desc: f32,
}

struct Shaped {
    font: Arc<Font>,
    gid: u16,
    adv: f32,
    dx: f32,
    dy: f32,
    byte: usize,
}

fn shape_run(s: &str, base: usize, font: &Arc<Font>, weight: u16, rtl: bool, out: &mut Vec<Shaped>) {
    let mut face = rustybuzz::Face::from_slice(font.data, font.index).unwrap();
    if weight > 0 {
        face.set_variations(&[rustybuzz::Variation { tag: WGHT, value: weight as f32 }]);
    }
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(s);
    buf.guess_segment_properties();
    buf.set_direction(if rtl { rustybuzz::Direction::RightToLeft } else { rustybuzz::Direction::LeftToRight });
    let g = rustybuzz::shape(&face, &[], buf);
    let k = EM / font.upem;
    for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
        out.push(Shaped {
            font: font.clone(),
            gid: i.glyph_id as u16,
            adv: p.x_advance as f32 * k,
            dx: p.x_offset as f32 * k,
            dy: -p.y_offset as f32 * k,
            byte: base + i.cluster as usize,
        });
    }
}

/// Shape `s`, splitting it wherever a character needs a fallback font.
fn shape(s: &str, base: usize, fonts_: &[Arc<Font>], weight: f32, rtl: bool, out: &mut Vec<Shaped>) {
    let pick = |c: char| fonts_.iter().position(|f| f.glyph_for(c).is_some());
    let mut runs: Vec<(usize, usize, usize)> = vec![];
    let emoji = fonts_.iter().position(|f| f.is_color);
    for (i, g) in s.grapheme_indices(true) {
        let c = g.chars().next().unwrap();
        let joiner = ('\u{300}'..='\u{36f}').contains(&c)
            || ('\u{64b}'..='\u{65f}').contains(&c)
            || ('\u{200b}'..='\u{200f}').contains(&c)
            || ('\u{fe00}'..='\u{fe0f}').contains(&c);
        let f = match runs.last() {
            _ if emoji.is_some() && is_emoji(g) => emoji.unwrap(),
            Some(r) if joiner => r.0,
            _ => pick(c).unwrap_or(0),
        };
        let end = i + g.len();
        match runs.last_mut() {
            Some(r) if r.0 == f => r.2 = end,
            _ => runs.push((f, i, end)),
        }
    }
    if rtl {
        runs.reverse();
    }
    for (f, a, b) in runs {
        let font = &fonts_[f];
        shape_run(&s[a..b], base + a, font, font.clamp_weight(weight), rtl, out);
    }
}

pub fn layout(spec: &TextSpec, text: &str) -> Result<Layout, String> {
    let weight = spec.weight.unwrap_or(400.0);
    let main = fonts().get(&spec.font, weight, spec.italic)?;
    let mut fs = vec![main.clone()];
    if text.graphemes(true).any(is_emoji) {
        fs.push(fonts().get(spec.emoji.as_deref().unwrap_or(EMOJI), 400.0, false)?);
    }
    if text.chars().any(|c| !c.is_whitespace() && main.glyph_for(c).is_none()) {
        for f in FALLBACKS {
            if let Ok(f) = fonts().get(f, weight, false) {
                fs.push(f);
            }
        }
    }
    let k = spec.size / EM;
    let space = main.glyph_for(' ').map(|g| main.outline(g, main.clamp_weight(weight)).adv).unwrap_or(EM * 0.25) * k
        + spec.spacing
        + spec.word_spacing;

    // Emoji are drawn a little taller than capitals and centred on them.
    let fit = |f: &Font| {
        if !f.is_color || std::ptr::eq(Arc::as_ptr(&main), f) {
            return (1.0, 0.0);
        }
        let es = main.cap * 1.3 / (f.asc + f.desc).max(1.0);
        (es, (-main.cap / 2.0 + (f.asc - f.desc) / 2.0 * es) * k)
    };

    // 1. Break into lines of word byte ranges.
    let mut lines: Vec<Vec<(usize, usize)>> = vec![];
    let mut start = 0;
    for para in text.split('\n') {
        let mut line = vec![];
        let mut x = 0.0;
        let mut p = 0;
        while p < para.len() {
            let rest = &para[p..];
            let c = rest.chars().next().unwrap();
            if c.is_whitespace() {
                p += c.len_utf8();
                continue;
            }
            let len = rest.find(char::is_whitespace).unwrap_or(rest.len());
            if let Some(mw) = spec.max_width {
                let mut tmp = vec![];
                shape(&rest[..len], 0, &fs, weight, false, &mut tmp);
                let w: f32 = tmp.iter().map(|g| g.adv * k * fit(&g.font).0 + spec.spacing).sum();
                if !line.is_empty() && x + w > mw {
                    lines.push(std::mem::take(&mut line));
                    x = 0.0;
                }
                x += w + space;
            }
            line.push((start + p, start + p + len));
            p += len;
        }
        lines.push(line);
        start += para.len() + 1;
    }

    // 2. Shape each line in visual order.
    let lh = (main.asc + main.desc) * k * spec.line_height;
    let cap = main.cap * k;
    let total_h = cap + lh * (lines.len() - 1) as f32;
    let mut glyphs: Vec<Glyph> = vec![];
    let mut word_text = vec![];
    let mut widths = vec![];
    let mut word_base = 0;
    for (li, words) in lines.iter().enumerate() {
        let y = -total_h / 2.0 + cap + lh * li as f32;
        let first = glyphs.len();
        let mut x = 0.0f32;
        if let (Some(a), Some(b)) = (words.first(), words.last()) {
            let (a, b) = (a.0, b.1);
            let s = &text[a..b];
            let bidi = unicode_bidi::BidiInfo::new(s, None);
            let para = &bidi.paragraphs[0];
            let (levels, runs) = bidi.visual_runs(para, para.range.clone());
            let mut any = false;
            for run in runs {
                let rtl = levels[run.start].is_rtl();
                let mut parts: Vec<(usize, usize, usize)> = words
                    .iter()
                    .enumerate()
                    .filter_map(|(wi, w)| {
                        let (p, q) = (w.0.max(a + run.start), w.1.min(a + run.end));
                        (p < q).then_some((wi, p, q))
                    })
                    .collect();
                if rtl {
                    parts.reverse();
                }
                let mut prev_word = glyphs[first..].last().map(|g| g.word);
                for (wi, p, q) in parts {
                    let word = word_base + wi;
                    if any && prev_word != Some(word) {
                        x += space;
                    }
                    any = true;
                    prev_word = Some(word);
                    let mut sh = vec![];
                    shape(&text[p..q], p, &fs, weight, rtl, &mut sh);
                    for g in sh {
                        let (es, ey) = fit(&g.font);
                        let k = k * es;
                        glyphs.push(Glyph {
                            weight: g.font.clamp_weight(weight),
                            font: g.font,
                            gid: g.gid,
                            x: x + g.dx * k,
                            y: y + g.dy * k + ey,
                            adv: g.adv * k,
                            size: spec.size * es,
                            ch: 0,
                            word,
                            line: li,
                            byte: g.byte,
                        });
                        x += g.adv * k + if g.adv > 0.0 { spec.spacing } else { 0.0 };
                    }
                }
            }
        }
        if x > 0.0 {
            x -= spec.spacing;
        }
        widths.push(x);
        for w in words {
            word_text.push(text[w.0..w.1].to_string());
        }
        word_base += words.len();
    }
    let maxw = widths.iter().cloned().fold(0.0, f32::max);
    for g in &mut glyphs {
        g.x += -maxw / 2.0 + (maxw - widths[g.line]) * spec.align;
    }

    // 3. Reading order, so staggered animation follows how people read.
    glyphs.sort_by_key(|g| g.byte);
    let mut n = 0;
    let mut starts = vec![];
    for i in 0..glyphs.len() {
        if i > 0 && glyphs[i].byte != glyphs[i - 1].byte {
            n += 1;
        }
        if starts.len() <= n {
            starts.push(glyphs[i].byte);
        }
        glyphs[i].ch = n;
    }
    let char_text = starts
        .iter()
        .enumerate()
        .map(|(i, &b)| {
            let e = starts.get(i + 1).copied().unwrap_or(text.len());
            text[b..e].split_whitespace().next().unwrap_or("").to_string()
        })
        .collect::<Vec<_>>();

    let mut chars = vec![Rect::EMPTY; char_text.len()];
    let mut words = vec![Rect::EMPTY; word_text.len()];
    let mut lrects = vec![Rect::EMPTY; lines.len()];
    let mut ink = Rect::EMPTY;
    for g in &glyphs {
        let r = Rect { x0: g.x, y0: g.y - cap, x1: g.x + g.adv, y1: g.y };
        chars[g.ch].join(r);
        words[g.word].join(r);
        lrects[g.line].join(r);
        if let Some(p) = &g.font.outline(g.gid, g.weight).path {
            let b = p.bounds();
            let k = g.size / EM;
            ink.join(Rect { x0: g.x + b.left() * k, y0: g.y + b.top() * k, x1: g.x + b.right() * k, y1: g.y + b.bottom() * k });
        }
    }
    let bbox = Rect { x0: -maxw / 2.0, y0: -total_h / 2.0, x1: maxw / 2.0, y1: total_h / 2.0 };
    for r in lrects.iter_mut().chain(std::iter::once(&mut ink)) {
        if r.x0 > r.x1 {
            *r = Rect { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 };
        }
    }
    Ok(Layout {
        glyphs,
        chars,
        words,
        lines: lrects,
        bbox,
        ink,
        word_text,
        char_text,
        align: spec.align,
        asc: main.asc * k,
        desc: main.desc * k,
    })
}

impl Glyph {
    pub fn base(&self) -> Transform {
        let k = self.size / EM;
        Transform::from_row(k, 0.0, 0.0, k, self.x, self.y)
    }
}
