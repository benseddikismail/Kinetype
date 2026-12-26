//! Photo and video sources. Decoding goes through ffmpeg for video and the
//! `image` crate for photos. Everything is resized once, up front.
use crate::ir::MediaSpec;
use std::collections::VecDeque;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::Pixmap;

static FFMPEG: OnceLock<String> = OnceLock::new();
pub fn set_ffmpeg(p: String) {
    let _ = FFMPEG.set(p);
}
pub fn ffmpeg() -> &'static str {
    FFMPEG.get().map(|s| s.as_str()).unwrap_or("ffmpeg")
}

pub enum Source {
    Still(Arc<Pixmap>),
    Video(Video),
}

/// Sequential decoder with a sliding window, shared by all render threads.
pub struct Video {
    spec: MediaSpec,
    w: u32,
    h: u32,
    fps: f32,
    state: Mutex<State>,
}
struct State {
    child: Option<Child>,
    next: i64,
    cache: VecDeque<(i64, Arc<Pixmap>)>,
    eof: bool,
}
/// Frames kept behind the newest decoded one; larger than the render window.
const WINDOW: usize = 48;

impl Drop for Video {
    fn drop(&mut self) {
        if let Ok(s) = self.state.get_mut() {
            if let Some(c) = &mut s.child {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Source {
    /// `px` is device pixels per design unit.
    pub fn open(spec: &MediaSpec, px: f32, fps: f32, zoom: f32) -> Result<Source, String> {
        let (w, h) = (((spec.w * px).round() as u32).max(2), ((spec.h * px).round() as u32).max(2));
        if spec.video {
            let v = Video {
                spec: spec.clone(),
                w,
                h,
                fps,
                state: Mutex::new(State { child: None, next: 0, cache: VecDeque::new(), eof: false }),
            };
            v.get(0)?;
            return Ok(Source::Video(v));
        }
        let img = image::ImageReader::open(&spec.src)
            .map_err(|e| format!("cannot open image '{}': {e}", spec.src))?
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| format!("cannot decode image '{}': {e}", spec.src))?;
        // Keep spare resolution for zooms, but never more than the source has.
        let (iw, ih) = (img.width() as f32, img.height() as f32);
        let fit = if spec.contain { (w as f32 / iw).min(h as f32 / ih) } else { (w as f32 / iw).max(h as f32 / ih) };
        let extra = zoom.clamp(1.0, 2.0).min((1.0 / fit).max(1.0));
        let (tw, th) = ((w as f32 * extra).round() as u32, (h as f32 * extra).round() as u32);
        let k = fit * extra;
        let r = img
            .resize_exact(
                ((iw * k).round() as u32).max(1),
                ((ih * k).round() as u32).max(1),
                image::imageops::FilterType::CatmullRom,
            )
            .to_rgba8();
        let mut out = Pixmap::new(tw, th).unwrap();
        let (ox, oy) = ((r.width() as i32 - tw as i32) / 2, (r.height() as i32 - th as i32) / 2);
        for y in 0..th as i32 {
            for x in 0..tw as i32 {
                let (sx, sy) = (x + ox, y + oy);
                if sx >= 0 && sy >= 0 && sx < r.width() as i32 && sy < r.height() as i32 {
                    let p = r.get_pixel(sx as u32, sy as u32).0;
                    let c = tiny_skia::ColorU8::from_rgba(p[0], p[1], p[2], p[3]).premultiply();
                    out.pixels_mut()[(y as u32 * tw + x as u32) as usize] = c;
                }
            }
        }
        filters(&mut out, spec, px * extra);
        Ok(Source::Still(Arc::new(out)))
    }

    pub fn frame(&self, local: f32) -> Result<Arc<Pixmap>, String> {
        match self {
            Source::Still(p) => Ok(p.clone()),
            Source::Video(v) => v.get(((local.max(0.0)) * v.fps + 0.01) as i64),
        }
    }
}

impl Video {
    fn spawn(&self, from: i64) -> Result<Child, String> {
        let s = &self.spec;
        let mut c = Command::new(ffmpeg());
        c.args(["-v", "error", "-nostdin"]);
        if s.looped {
            c.args(["-stream_loop", "-1"]);
        }
        let ss = s.offset + from as f32 / self.fps * s.speed;
        if ss > 0.0 {
            c.args(["-ss", &format!("{ss:.4}")]);
        }
        let fit = if s.contain {
            format!(
                "scale={0}:{1}:force_original_aspect_ratio=decrease,format=rgba,pad={0}:{1}:-1:-1:color=black@0",
                self.w, self.h
            )
        } else {
            format!("scale={0}:{1}:force_original_aspect_ratio=increase,crop={0}:{1}", self.w, self.h)
        };
        c.args(["-i", &s.src, "-an", "-sn", "-vf"])
            .arg(format!("setpts=(PTS-STARTPTS)/{},fps={},{fit}", s.speed, self.fps))
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "-"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
        c.spawn().map_err(|e| format!("cannot start ffmpeg: {e}"))
    }

    fn get(&self, idx: i64) -> Result<Arc<Pixmap>, String> {
        let mut st = self.state.lock().unwrap();
        if let Some((_, p)) = st.cache.iter().find(|c| c.0 == idx) {
            return Ok(p.clone());
        }
        let first = st.cache.front().map(|c| c.0).unwrap_or(0);
        if st.child.is_none() || idx < first || idx > st.next + 240 {
            if let Some(mut c) = st.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
            st.child = Some(self.spawn(idx)?);
            st.next = idx;
            st.eof = false;
            st.cache.clear();
        }
        while st.next <= idx && !st.eof {
            let mut buf = vec![0u8; (self.w * self.h * 4) as usize];
            let ok = st.child.as_mut().unwrap().stdout.as_mut().unwrap().read_exact(&mut buf).is_ok();
            if !ok {
                st.eof = true;
                break;
            }
            let mut p = Pixmap::from_vec(buf, tiny_skia::IntSize::from_wh(self.w, self.h).unwrap()).unwrap();
            filters(&mut p, &self.spec, self.w as f32 / self.spec.w);
            let n = st.next;
            st.cache.push_back((n, Arc::new(p)));
            st.next += 1;
            if st.cache.len() > WINDOW {
                st.cache.pop_front();
            }
        }
        // Past the end of a non-looping clip we hold its last frame.
        st.cache
            .iter()
            .find(|c| c.0 == idx)
            .or(st.cache.back())
            .map(|c| c.1.clone())
            .ok_or_else(|| format!("cannot decode video '{}'", self.spec.src))
    }
}

fn filters(p: &mut Pixmap, s: &MediaSpec, px: f32) {
    if s.blur > 0.0 {
        crate::raster::blur(p, s.blur * px);
        if !s.contain {
            crate::raster::fill_edges(p);
        }
    }
    if s.dim > 0.0 || s.grayscale > 0.0 || s.tint.is_some() {
        let k = 1.0 - s.dim;
        let tint = s.tint.unwrap_or([0.0; 4]);
        for c in p.data_mut().chunks_exact_mut(4) {
            let a = c[3] as f32 / 255.0;
            let l = c[0] as f32 * 0.2126 + c[1] as f32 * 0.7152 + c[2] as f32 * 0.0722;
            for i in 0..3 {
                let v = c[i] as f32 + (l - c[i] as f32) * s.grayscale;
                let v = v + (tint[i] * 255.0 * a - v) * tint[3];
                c[i] = (v * k) as u8;
            }
        }
    }
    if s.radius > 0.0 {
        round_corners(p, s.radius * px);
    }
}

fn round_corners(p: &mut Pixmap, r: f32) {
    let (w, h) = (p.width() as f32, p.height() as f32);
    let r = r.min(w / 2.0).min(h / 2.0);
    let ww = p.width() as usize;
    for y in 0..p.height() as usize {
        let fy = y as f32 + 0.5;
        let dy = (r - fy).max(fy - (h - r)).max(0.0);
        if dy == 0.0 {
            continue;
        }
        for x in 0..ww {
            let fx = x as f32 + 0.5;
            let dx = (r - fx).max(fx - (w - r)).max(0.0);
            if dx == 0.0 {
                continue;
            }
            let a = (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
            if a < 1.0 {
                for c in &mut p.data_mut()[(y * ww + x) * 4..(y * ww + x) * 4 + 4] {
                    *c = (*c as f32 * a) as u8;
                }
            }
        }
    }
}
