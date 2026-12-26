//! Render engine for Kinetype. See docs/ARCHITECTURE.md for the overview.
#![allow(
    clippy::too_many_arguments,
    clippy::needless_range_loop,
    clippy::large_enum_variant,
    clippy::type_complexity,
    clippy::chunks_exact_to_as_chunks,
    clippy::ptr_arg
)]
pub mod audio;
pub mod background;
pub mod emoji;
pub mod encode;
pub mod font;
pub mod ir;
pub mod media;
pub mod music;
pub mod pen;
pub mod physics;
pub mod post;
pub mod raster;
pub mod render;

use pyo3::exceptions::{PyKeyboardInterrupt, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use serde_json::json;

fn err(e: impl ToString) -> PyErr {
    PyRuntimeError::new_err(e.to_string())
}
fn scene(s: &str) -> PyResult<ir::Scene> {
    serde_json::from_str(s).map_err(|e| err(format!("invalid scene: {e}")))
}

/// Set the bundled font folder and the ffmpeg executable.
#[pyfunction]
fn init(font_dir: String, ffmpeg: String) {
    font::init(font_dir.into());
    media::set_ffmpeg(ffmpeg);
}

/// Measure text. Returns JSON with boxes for chars, words and lines.
#[pyfunction]
fn layout(py: Python<'_>, spec: &str) -> PyResult<String> {
    let s: ir::TextSpec = serde_json::from_str(spec).map_err(err)?;
    let l = py.detach(|| font::layout(&s, &s.text)).map_err(err)?;
    let r = |r: &font::Rect| json!([r.x0, r.y0, r.x1, r.y1]);
    let mut cw = vec![0; l.chars.len()];
    let mut cl = vec![0; l.chars.len()];
    let mut wl = vec![0; l.words.len()];
    for g in &l.glyphs {
        cw[g.ch] = g.word;
        cl[g.ch] = g.line;
        wl[g.word] = g.line;
    }
    Ok(json!({
        "chars": l.chars.iter().map(r).collect::<Vec<_>>(), "words": l.words.iter().map(r).collect::<Vec<_>>(),
        "lines": l.lines.iter().map(r).collect::<Vec<_>>(), "bbox": r(&l.bbox), "ink": r(&l.ink),
        "char_text": l.char_text, "word_text": l.word_text, "char_word": cw, "char_line": cl, "word_line": wl,
        "asc": l.asc, "desc": l.desc,
    })
    .to_string())
}

/// Natural writing time and pen speed profile for every character.
#[pyfunction]
fn pen_info(py: Python<'_>, spec: &str) -> PyResult<String> {
    use rayon::prelude::*;
    let s: ir::TextSpec = serde_json::from_str(spec).map_err(err)?;
    let v = py
        .detach(|| -> Result<_, String> {
            let l = font::layout(&s, &s.text)?;
            let mut out = vec![(0.0f32, vec![0.0f32; pen::PROFILE], 0usize); l.chars.len()];
            let pens: Vec<_> = l.glyphs.par_iter().map(|g| (g.ch, pen::get(&g.font, g.gid, g.weight))).collect();
            for (c, p) in pens {
                // Glyphs sharing a character (accents) are written together.
                if p.dur > out[c].0 {
                    out[c].0 = p.dur;
                }
                for (a, b) in out[c].1.iter_mut().zip(p.profile) {
                    *a = a.max(b);
                }
                out[c].2 += p.strokes;
            }
            Ok(out)
        })
        .map_err(err)?;
    Ok(json!(v).to_string())
}

/// Render one frame as straight-alpha RGBA. Returns (width, height, bytes).
#[pyfunction]
fn frames<'py>(py: Python<'py>, scene_json: &str, times: Vec<f32>) -> PyResult<Vec<(u32, u32, Bound<'py, PyBytes>)>> {
    use rayon::prelude::*;
    let s = scene(scene_json)?;
    let v = py
        .detach(|| -> Result<Vec<_>, String> {
            let r = render::Renderer::new(s)?;
            let n = r.frames();
            times
                .par_iter()
                .map(|t| {
                    let i = ((t * r.scene.fps).round().max(0.0) as usize).min(n - 1);
                    r.frame(i).map(|p| (p.width(), p.height(), encode::straight(&p)))
                })
                .collect()
        })
        .map_err(err)?;
    Ok(v.into_iter().map(|(w, h, b)| (w, h, PyBytes::new(py, &b))).collect())
}

/// Render the scene to a file.
#[pyfunction]
#[pyo3(signature = (scene_json, out, args, rgba, wav=None, threads=0, progress=None))]
fn render_video(
    py: Python<'_>,
    scene_json: &str,
    out: &str,
    args: Vec<String>,
    rgba: bool,
    wav: Option<&str>,
    threads: usize,
    progress: Option<Py<PyAny>>,
) -> PyResult<()> {
    let s = scene(scene_json)?;
    let mut interrupted = false;
    let threads = if threads == 0 { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4) } else { threads };
    let r = py.detach(|| -> Result<(), String> {
        let r = render::Renderer::new(s)?;
        let job = encode::Job { out, wav, args, rgba, threads };
        let mut last = std::time::Instant::now();
        encode::encode(&r, &job, |i, n| {
            if i != n && last.elapsed().as_millis() < 60 {
                return true;
            }
            last = std::time::Instant::now();
            Python::attach(|py| {
                if py.check_signals().is_err() {
                    interrupted = true;
                    return false;
                }
                if let Some(p) = &progress {
                    let _ = p.call1(py, (i, n));
                }
                true
            })
        })
    });
    if interrupted {
        return Err(PyKeyboardInterrupt::new_err("render interrupted"));
    }
    r.map_err(err)
}

/// Mix the scene's audio cues into a 48 kHz stereo WAV.
#[pyfunction]
fn render_audio(py: Python<'_>, scene_json: &str, out: &str) -> PyResult<()> {
    let s = scene(scene_json)?;
    py.detach(|| {
        let b = audio::mix(&s.audio, s.duration, s.volume)?;
        audio::write_wav(out, &b).map_err(|e| format!("cannot write '{out}': {e}"))
    })
    .map_err(err)
}

/// Everything Kinetype hears in a song, as JSON.
#[pyfunction]
fn analyze_music(py: Python<'_>, path: &str) -> PyResult<String> {
    py.detach(|| music::analyze(path).and_then(|a| serde_json::to_string(&a).map_err(|e| e.to_string()))).map_err(err)
}

/// Break a text into shards. Returns JSON.
#[pyfunction]
fn fracture(py: Python<'_>, spec: &str, pieces: f32, from: [f32; 2], seed: u32) -> PyResult<String> {
    let s: ir::TextSpec = serde_json::from_str(spec).map_err(err)?;
    py.detach(|| {
        let l = font::layout(&s, &s.text)?;
        serde_json::to_string(&physics::fracture(&l, pieces, from, seed)).map_err(|e| e.to_string())
    })
    .map_err(err)
}

/// Let the letters of a text, or given shards, move under gravity. Returns JSON.
#[pyfunction]
#[pyo3(signature = (spec, world, shards=None))]
fn simulate(py: Python<'_>, spec: &str, world: &str, shards: Option<&str>) -> PyResult<String> {
    let s: ir::TextSpec = serde_json::from_str(spec).map_err(err)?;
    let w: physics::World = serde_json::from_str(world).map_err(err)?;
    let p: Option<Vec<ir::Piece>> = shards.map(serde_json::from_str).transpose().map_err(err)?;
    py.detach(|| {
        let items = match p {
            Some(p) => p.into_iter().map(|p| (p.polys, p.center)).collect(),
            None => physics::letters(&font::layout(&s, &s.text)?),
        };
        serde_json::to_string(&physics::simulate(&items, &w)).map_err(|e| e.to_string())
    })
    .map_err(err)
}

/// Visible texts at the given times: [[layer, text, box, opacity, colour], ...].
#[pyfunction]
fn inspect(py: Python<'_>, scene_json: &str, times: Vec<f32>) -> PyResult<String> {
    let s = scene(scene_json)?;
    let v = py
        .detach(|| -> Result<_, String> {
            let r = render::Renderer::new(s)?;
            let n = r.frames();
            Ok(times.iter().map(|t| r.inspect(((t * r.scene.fps).round().max(0.0) as usize).min(n - 1))).collect::<Vec<_>>())
        })
        .map_err(err)?;
    Ok(json!(v).to_string())
}

#[pyfunction]
fn sounds() -> Vec<(&'static str, &'static str)> {
    audio::SOUNDS.to_vec()
}

#[pyfunction]
#[pyo3(signature = (system=false))]
fn font_families(system: bool) -> Vec<String> {
    font::fonts().families(system)
}

#[pymodule]
fn _engine(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    m.add_function(wrap_pyfunction!(init, m)?)?;
    m.add_function(wrap_pyfunction!(layout, m)?)?;
    m.add_function(wrap_pyfunction!(pen_info, m)?)?;
    m.add_function(wrap_pyfunction!(frames, m)?)?;
    m.add_function(wrap_pyfunction!(render_video, m)?)?;
    m.add_function(wrap_pyfunction!(render_audio, m)?)?;
    m.add_function(wrap_pyfunction!(analyze_music, m)?)?;
    m.add_function(wrap_pyfunction!(fracture, m)?)?;
    m.add_function(wrap_pyfunction!(simulate, m)?)?;
    m.add_function(wrap_pyfunction!(inspect, m)?)?;
    m.add_function(wrap_pyfunction!(sounds, m)?)?;
    m.add_function(wrap_pyfunction!(font_families, m)?)?;
    Ok(())
}
