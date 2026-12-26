//! Parallel rendering into an ffmpeg pipe.
use crate::render::Renderer;
use std::collections::BTreeMap;
use std::io::{BufWriter, Read, Write};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Condvar, Mutex};
use tiny_skia::Pixmap;

/// BT.709 limited-range I420. Doing this on the render threads sends 1.5 bytes
/// per pixel through the pipe instead of 4 and skips ffmpeg's converter.
pub fn i420(p: &Pixmap) -> Vec<u8> {
    let (w, h) = (p.width() as usize, p.height() as usize);
    let (cw, ch) = (w / 2, h / 2);
    let mut o = vec![0u8; w * h + 2 * cw * ch];
    let (ys, uv) = o.split_at_mut(w * h);
    let (us, vs) = uv.split_at_mut(cw * ch);
    for (y, c) in ys.iter_mut().zip(p.data().chunks_exact(4)) {
        *y = ((11966 * c[0] as i32 + 40254 * c[1] as i32 + 4064 * c[2] as i32 + 32768 + (16 << 16)) >> 16) as u8;
    }
    let d = p.data();
    for y in 0..ch {
        let r0 = &d[y * 2 * w * 4..][..w * 4];
        let r1 = &d[(y * 2 + 1) * w * 4..][..w * 4];
        for x in 0..cw {
            let i = x * 8;
            let s = |c: usize| r0[i + c] as i32 + r0[i + 4 + c] as i32 + r1[i + c] as i32 + r1[i + 4 + c] as i32;
            let (r, g, b) = (s(0), s(1), s(2));
            us[y * cw + x] = ((-6596 * r - 22188 * g + 28784 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
            vs[y * cw + x] = ((28784 * r - 26145 * g - 2639 * b + (128 << 18) + (1 << 17)) >> 18) as u8;
        }
    }
    o
}

/// Straight-alpha RGBA, which is what video codecs with alpha expect.
pub fn straight(p: &Pixmap) -> Vec<u8> {
    let mut v = p.data().to_vec();
    for c in v.chunks_exact_mut(4) {
        let a = c[3] as u32;
        if a > 0 && a < 255 {
            for q in &mut c[..3] {
                *q = ((*q as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    v
}

pub struct Job<'a> {
    pub out: &'a str,
    pub wav: Option<&'a str>,
    pub args: Vec<String>,
    pub rgba: bool,
    pub threads: usize,
}

pub fn encode(r: &Renderer, job: &Job, mut progress: impl FnMut(usize, usize) -> bool) -> Result<(), String> {
    let total = r.frames();
    let s = &r.scene;
    let mut c = Command::new(crate::media::ffmpeg());
    c.args(["-y", "-v", "error", "-nostdin", "-f", "rawvideo", "-pix_fmt", if job.rgba { "rgba" } else { "yuv420p" }]);
    if !job.rgba {
        c.args(["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709"]);
    }
    c.args(["-s", &format!("{}x{}", s.w, s.h), "-r", &s.fps.to_string(), "-i", "-"]);
    if let Some(w) = job.wav {
        c.args(["-i", w]);
    }
    c.args(&job.args).arg(job.out);
    let mut child = c
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start ffmpeg: {e}"))?;
    let mut pipe = BufWriter::with_capacity(1 << 20, child.stdin.take().unwrap());
    let mut errpipe = child.stderr.take().unwrap();
    let errs = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = errpipe.read_to_string(&mut s);
        s
    });

    let threads = job.threads.max(1);
    // Bounds memory, and keeps requests inside the video decoder's window.
    let window = (threads * 2).min(40);
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let written = Mutex::new(0usize);
    let room = Condvar::new();
    let (tx, rx) = mpsc::channel::<(usize, Result<Vec<u8>, String>)>();
    let mut fail: Option<String> = None;
    std::thread::scope(|sc| {
        for _ in 0..threads {
            let tx = tx.clone();
            let (next, stop, written, room) = (&next, &stop, &written, &room);
            sc.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= total {
                    break;
                }
                {
                    let mut w = written.lock().unwrap();
                    while i >= *w + window && !stop.load(Ordering::Relaxed) {
                        w = room.wait(w).unwrap();
                    }
                }
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let f = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| r.frame(i)))
                    .unwrap_or_else(|_| Err(format!("internal error while rendering frame {i}")))
                    .map(|p| if job.rgba { straight(&p) } else { i420(&p) });
                if tx.send((i, f)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
        let mut held = BTreeMap::new();
        let mut at = 0;
        'main: for (i, f) in rx.iter() {
            held.insert(i, f);
            while let Some(f) = held.remove(&at) {
                let ok = match f {
                    Ok(b) => pipe.write_all(&b).map_err(|_| String::from("ffmpeg stopped early")),
                    Err(e) => Err(e),
                };
                if let Err(e) = ok {
                    fail = Some(e);
                    break 'main;
                }
                at += 1;
                *written.lock().unwrap() = at;
                room.notify_all();
                if !progress(at, total) {
                    fail = Some("interrupted".into());
                    break 'main;
                }
            }
        }
        {
            // Taking the lock orders this with a worker about to wait.
            let _g = written.lock().unwrap();
            stop.store(true, Ordering::Relaxed);
        }
        room.notify_all();
    });
    if pipe.flush().is_err() && fail.is_none() {
        fail = Some("ffmpeg stopped early".into());
    }
    drop(pipe);
    if fail.as_deref() == Some("interrupted") {
        let _ = child.kill();
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    let err = errs.join().unwrap_or_default();
    match fail {
        Some(e) => Err(if err.trim().is_empty() { e } else { format!("{e}: {}", err.trim()) }),
        None if !st.success() => Err(format!("ffmpeg failed: {}", err.trim())),
        None => Ok(()),
    }
}
