//! Listening to a song: tempo, beats, bars, drops, key and frequency bands.
//!
//! The approach follows well-known methods popularised by librosa: onset strength
//! as the positive change of a log-mel spectrogram, tempo from its
//! autocorrelation, beats by dynamic programming (Ellis 2007), and key by
//! correlating a chromagram with Krumhansl's profiles. Written from the papers.
use crate::audio::{decode, SR};
use rayon::prelude::*;
use rustfft::{num_complex::Complex, FftPlanner};
use serde::Serialize;

const HOP: usize = 480;
const FPS: f32 = SR / HOP as f32;
pub const BANDS: usize = 16;

#[derive(Serialize)]
pub struct Analysis {
    pub duration: f32,
    pub bpm: f32,
    pub beats: Vec<f32>,
    pub downbeats: Vec<f32>,
    pub onsets: Vec<f32>,
    pub drops: Vec<f32>,
    pub key: String,
    pub key_confidence: f32,
    /// Values per second in the envelopes below.
    pub rate: f32,
    pub loudness: Vec<f32>,
    pub bass: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
    pub bands: Vec<Vec<f32>>,
}

fn spectra(x: &[f32], n: usize, hop: usize) -> Vec<Vec<f32>> {
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let win: Vec<f32> = (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos()).collect();
    let norm = 4.0 / n as f32;
    (0..x.len().div_ceil(hop))
        .into_par_iter()
        .map(|f| {
            // Frames are centred on their time.
            let s = (f * hop) as i64 - n as i64 / 2;
            let mut b: Vec<Complex<f32>> = (0..n)
                .map(|i| {
                    let j = s + i as i64;
                    Complex::new(if j >= 0 { x.get(j as usize).copied().unwrap_or(0.0) } else { 0.0 } * win[i], 0.0)
                })
                .collect();
            fft.process(&mut b);
            b[..n / 2].iter().map(|c| c.norm() * norm).collect()
        })
        .collect()
}

fn mel(f: f32) -> f32 {
    2595.0 * (1.0 + f / 700.0).log10()
}
fn hz(m: f32) -> f32 {
    700.0 * (10f32.powf(m / 2595.0) - 1.0)
}

/// Fast attack, slow release, scaled so that loud moments reach 1.
fn envelope(e: Vec<f32>) -> Vec<f32> {
    let mut s = e.clone();
    s.sort_by(f32::total_cmp);
    let top = s.get(s.len() * 97 / 100).copied().unwrap_or(1.0).max(1e-5);
    let mut v = 0.0f32;
    let full: Vec<f32> = e
        .iter()
        .map(|x| {
            v = (x / top).min(1.2).max(v * 0.93);
            v.min(1.0)
        })
        .collect();
    // 100 per second down to 50.
    full.chunks(2).map(|c| c.iter().cloned().fold(0.0, f32::max)).collect()
}

pub fn analyze(path: &str) -> Result<Analysis, String> {
    let x: Vec<f32> = decode(path)?.iter().map(|s| (s[0] + s[1]) * 0.5).collect();
    let duration = x.len() as f32 / SR;
    const N: usize = 2048;
    let sp = spectra(&x, N, HOP);
    let len = sp.len();
    let bin = |f: f32| ((f * N as f32 / SR) as usize).min(N / 2 - 1);

    // Onset strength.
    const M: usize = 48;
    let edge: Vec<usize> =
        (0..=M + 1).map(|i| bin(hz(mel(30.0) + (mel(14000.0) - mel(30.0)) * i as f32 / (M + 1) as f32))).collect();
    let logm: Vec<[f32; M]> = sp
        .par_iter()
        .map(|s| {
            std::array::from_fn(|m| {
                let (a, b) = (edge[m], edge[m + 2].max(edge[m] + 1));
                let p = s[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32;
                (10.0 * (p + 1e-10).log10()).max(-80.0)
            })
        })
        .collect();
    let raw: Vec<f32> = (0..len)
        .map(|i| if i < 2 { 0.0 } else { (0..M).map(|m| (logm[i][m] - logm[i - 2][m]).max(0.0)).sum::<f32>() / M as f32 })
        .collect();
    let o: Vec<f32> = (0..len)
        .map(|i| {
            let (a, b) = (i.saturating_sub(40), (i + 41).min(len));
            (raw[i] - raw[a..b].iter().sum::<f32>() / (b - a) as f32).max(0.0)
        })
        .collect();
    let sd = (o.iter().map(|v| v * v).sum::<f32>() / len.max(1) as f32).sqrt().max(1e-6);
    let o: Vec<f32> = o.iter().map(|v| v / sd).collect();
    let peak = o.iter().cloned().fold(0.0, f32::max);
    let quiet = x.iter().fold(0.0f32, |a, v| a.max(v.abs())) < 1e-3;
    // Measured against click tracks: centred windows need no correction.
    const LAG: f32 = 0.0;
    let onsets: Vec<f32> = (3..len.saturating_sub(3))
        .filter(|&i| !quiet && o[i] > (peak * 0.12).max(0.8) && (i - 3..=i + 3).all(|j| o[j] <= o[i]))
        .map(|i| i as f32 / FPS + LAG)
        .collect();

    let (bpm, beats) = if quiet || len < 200 || onsets.len() < 4 { (0.0, vec![]) } else { track(&o) };
    let beats: Vec<f32> = beats.iter().map(|b| b + LAG).collect();

    // Energy bands.
    let sum = |a: f32, b: f32| -> Vec<f32> {
        let (i, j) = (bin(a).max(1), bin(b).max(bin(a).max(1) + 1));
        sp.iter().map(|s| (s[i..j].iter().map(|v| v * v).sum::<f32>()).sqrt()).collect()
    };
    let bands: Vec<Vec<f32>> = (0..BANDS)
        .into_par_iter()
        .map(|i| {
            let f = |k: usize| 45.0 * (12000.0f32 / 45.0).powf(k as f32 / BANDS as f32);
            envelope(sum(f(i), f(i + 1)))
        })
        .collect();
    let low = sum(25.0, 150.0);

    // Bars: the phase whose beats carry most low-end attack.
    let at = |v: &[f32], t: f32| {
        let i = (t * FPS) as usize;
        v[i.saturating_sub(3).min(len - 1)..(i + 5).min(len)].iter().cloned().fold(0.0, f32::max)
    };
    // Chords change on the first beat of a bar far more often than elsewhere.
    let chroma: Vec<[f32; 12]> = beats
        .iter()
        .enumerate()
        .map(|(i, b)| {
            let e = beats.get(i + 1).copied().unwrap_or(b + 0.5);
            let mut c = [0.0f32; 12];
            for s in &sp[((b + 0.04) * FPS) as usize % len..(((e - 0.02) * FPS) as usize).clamp(1, len)] {
                for k in bin(180.0)..bin(1600.0) {
                    if s[k] > s[k - 1] && s[k] >= s[k + 1] {
                        let p = 69.0 + 12.0 * (k as f32 * SR / N as f32 / 440.0).log2();
                        c[(p.round() as i32).rem_euclid(12) as usize] += s[k];
                    }
                }
            }
            let m = c.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            c.map(|v| v / m)
        })
        .collect();
    let change: Vec<f32> = (0..beats.len())
        .map(|i| if i == 0 { 0.0 } else { 1.0 - chroma[i].iter().zip(&chroma[i - 1]).map(|(a, b)| a * b).sum::<f32>() })
        .collect();
    let typical = low.iter().cloned().fold(1e-6, f32::max);
    let mut best = (0, -1.0);
    for ph in 0..4 {
        let v: Vec<f32> = beats.iter().skip(ph).step_by(4).map(|b| at(&low, *b) - at(&low, (b - 0.09).max(0.0)) * 0.7).collect();
        let m = v.iter().sum::<f32>() / v.len().max(1) as f32 / typical;
        let c: Vec<f32> = change.iter().skip(ph).step_by(4).copied().collect();
        let m = m * 0.5 + c.iter().sum::<f32>() / c.len().max(1) as f32 * 2.0;
        if m > best.1 * 1.02 {
            best = (ph, m);
        }
    }
    let downbeats: Vec<f32> = beats.iter().skip(best.0).step_by(4).copied().collect();

    // Drops: where the next two seconds are far fuller than the last two.
    let full: Vec<f32> = sum(25.0, 14000.0).iter().zip(&low).map(|(a, b)| a + b * 1.5).collect();
    let mut cum = vec![0.0f64];
    for v in &full {
        cum.push(cum.last().unwrap() + *v as f64);
    }
    let win = (2.0 * FPS) as usize;
    let rise: Vec<f32> = (0..len)
        .map(|i| {
            if i < win / 2 || i + win > len {
                return 0.0;
            }
            let a = (cum[i] - cum[i.saturating_sub(win)]) / win.min(i) as f64;
            let b = (cum[i + win] - cum[i]) / win as f64;
            ((b + 1e-4) / (a + 1e-4)).log2() as f32
        })
        .collect();
    let loud = cum[len] / len.max(1) as f64;
    let mut drops: Vec<f32> = vec![];
    for i in 0..len {
        let (a, b) = (i.saturating_sub(win * 2), (i + win * 2).min(len));
        if rise[i] > 0.7 && (cum[(i + win).min(len)] - cum[i]) / win as f64 > loud && rise[a..b].iter().all(|v| *v <= rise[i]) {
            let t = i as f32 / FPS;
            // People feel drops on a beat, so place them there.
            let t = beats
                .iter()
                .copied()
                .min_by(|p, q| (p - t).abs().total_cmp(&(q - t).abs()))
                .filter(|b| (b - t).abs() < 0.4)
                .unwrap_or(t);
            if drops.last().is_none_or(|d| t - d > 3.0) {
                drops.push(t);
            }
        }
    }
    let (key, key_confidence) = if quiet { (String::new(), 0.0) } else { find_key(&x) };
    Ok(Analysis {
        duration,
        bpm,
        beats,
        downbeats,
        onsets,
        drops,
        key,
        key_confidence,
        rate: FPS / 2.0,
        loudness: envelope(sum(25.0, 14000.0)),
        bass: envelope(low),
        mid: envelope(sum(300.0, 2500.0)),
        high: envelope(sum(5000.0, 14000.0)),
        bands,
    })
}

/// Tempo and beat times from onset strength.
fn track(o: &[f32]) -> (f32, Vec<f32>) {
    let n = o.len();
    // Autocorrelation, summed over multiples of the period, with a pull to 120 BPM.
    let ac: Vec<f32> = (0..(FPS * 4.2) as usize)
        .into_par_iter()
        .map(|l| if l >= n { 0.0 } else { o[l..].iter().zip(o).map(|(a, b)| a * b).sum::<f32>() / (n - l) as f32 })
        .collect();
    let at = |x: f32| {
        let i = x as usize;
        if i + 1 >= ac.len() {
            return 0.0;
        }
        ac[i] + (ac[i + 1] - ac[i]) * x.fract()
    };
    // Tolerate a little smearing at each multiple.
    let near = |x: f32| at(x).max(at(x - 0.7)).max(at(x + 0.7));
    let mut best = (0.0f32, 50.0f32);
    for i in 0..=560 {
        let bpm = 60.0 + i as f32 * 0.25;
        let p = 60.0 * FPS / bpm;
        let s = near(p) + 0.5 * near(2.0 * p) + 0.33 * near(3.0 * p) + 0.33 * near(4.0 * p);
        let w = (-0.5 * ((bpm / 120.0).log2() / 0.75).powi(2)).exp();
        if s * w > best.0 {
            best = (s * w, p);
        }
    }
    let p = best.1;
    // Best chain of beats: strong onsets, evenly spaced.
    let sm: Vec<f32> = (0..n)
        .map(|i| {
            let g = |d: i64| if i as i64 + d >= 0 { o.get((i as i64 + d) as usize).copied().unwrap_or(0.0) } else { 0.0 };
            0.5 * g(0) + 0.35 * g(-1).max(g(1)) + 0.15 * g(-2).max(g(2))
        })
        .collect();
    let (lo, hi) = ((p * 0.5) as usize, (p * 2.0) as usize);
    let cost: Vec<f32> = (lo..=hi).map(|d| -100.0 * (d.max(1) as f32 / p).ln().powi(2)).collect();
    let mut score = sm.clone();
    let mut back = vec![usize::MAX; n];
    for i in 0..n {
        let mut b = (0.0f32, usize::MAX);
        for d in lo.max(1)..=hi.min(i) {
            let v = score[i - d] + cost[d - lo];
            if v > b.0 {
                b = (v, i - d);
            }
        }
        score[i] += b.0;
        back[i] = b.1;
    }
    let tail = n.saturating_sub(hi);
    let mut i = (tail..n).max_by(|a, b| score[*a].total_cmp(&score[*b])).unwrap_or(0);
    let mut v = vec![];
    loop {
        v.push(i);
        if back[i] == usize::MAX {
            break;
        }
        i = back[i];
    }
    v.reverse();
    // Sub-frame positions from the shape of each peak.
    let t: Vec<f32> = v
        .iter()
        .map(|&i| {
            let (a, b, c) = (if i > 0 { sm[i - 1] } else { 0.0 }, sm[i], sm.get(i + 1).copied().unwrap_or(0.0));
            let q = a - 2.0 * b + c;
            (i as f32 + if q.abs() > 1e-6 { (0.5 * (a - c) / q).clamp(-0.5, 0.5) } else { 0.0 }) / FPS
        })
        .collect();
    if t.len() < 3 {
        return (60.0 * FPS / p, t);
    }
    // The slope of beat number against time is far more exact than one interval.
    let mut gaps: Vec<f32> = t.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_by(f32::total_cmp);
    let med = gaps[gaps.len() / 2];
    let good: Vec<(f32, f32)> = {
        let mut k = 0.0;
        let mut out = vec![(0.0, t[0])];
        for w in t.windows(2) {
            k += ((w[1] - w[0]) / med).round().max(1.0);
            out.push((k, w[1]));
        }
        out
    };
    let m = good.len() as f32;
    let (mk, mt) = (good.iter().map(|g| g.0).sum::<f32>() / m, good.iter().map(|g| g.1).sum::<f32>() / m);
    let slope = good.iter().map(|g| (g.0 - mk) * (g.1 - mt)).sum::<f32>() / good.iter().map(|g| (g.0 - mk).powi(2)).sum::<f32>();
    // A steady song gets a steady grid; one that drifts keeps its measured beats.
    let base = mt - slope * mk;
    let mut off: Vec<f32> = good.iter().map(|g| (g.1 - base - slope * g.0).abs()).collect();
    off.sort_by(f32::total_cmp);
    if off[off.len() * 9 / 10] < 0.03 {
        let shift = {
            let mut d: Vec<f32> = good.iter().map(|g| g.1 - base - slope * g.0).collect();
            d.sort_by(f32::total_cmp);
            d[d.len() / 2]
        };
        let n = good.last().unwrap().0 as usize;
        return (60.0 / slope, (0..=n).map(|k| (base + shift + slope * k as f32).max(0.0)).collect());
    }
    (60.0 / slope, t)
}

fn find_key(x: &[f32]) -> (String, f32) {
    const N: usize = 16384;
    let sp = spectra(x, N, 9600);
    let mut chroma = [0.0f32; 12];
    for s in &sp {
        let top = s.iter().cloned().fold(0.0, f32::max);
        if top < 1e-4 {
            continue;
        }
        let mut c = [0.0f32; 12];
        for i in (110.0 * N as f32 / SR) as usize..(2000.0 * N as f32 / SR) as usize {
            // Only spectral peaks carry pitch; the rest is noise and drums.
            if s[i] > top * 0.03 && s[i] > s[i - 1] && s[i] >= s[i + 1] {
                let q = s[i - 1] - 2.0 * s[i] + s[i + 1];
                let f = (i as f32 + if q != 0.0 { 0.5 * (s[i - 1] - s[i + 1]) / q } else { 0.0 }) * SR / N as f32;
                let p = 69.0 + 12.0 * (f / 440.0).log2();
                c[(p.round() as i32).rem_euclid(12) as usize] += s[i].sqrt() * (1.0 - 2.0 * (p - p.round()).abs());
            }
        }
        let m = c.iter().cloned().fold(1e-9, f32::max);
        for (a, b) in chroma.iter_mut().zip(c) {
            *a += b / m;
        }
    }
    const MAJ: [f32; 12] = [6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88];
    const MIN: [f32; 12] = [6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17];
    const NAME: [&str; 12] = ["C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B"];
    let cor = |prof: &[f32; 12], r: usize| {
        let (ma, mb) = (chroma.iter().sum::<f32>() / 12.0, prof.iter().sum::<f32>() / 12.0);
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        for i in 0..12 {
            let (u, v) = (chroma[(i + r) % 12] - ma, prof[i] - mb);
            a += u * v;
            b += u * u;
            c += v * v;
        }
        a / (b * c).sqrt().max(1e-9)
    };
    // C major and A minor share their notes; the opening bass note tells them apart.
    let mut low = [0.0f32; 12];
    let begin = sp.iter().position(|s| s.iter().any(|v| *v > 0.01)).unwrap_or(0);
    for s in sp.iter().skip(begin).take(8) {
        for i in (38.0 * N as f32 / SR) as usize..(150.0 * N as f32 / SR) as usize {
            if s[i] > s[i - 1] && s[i] >= s[i + 1] {
                let p = 69.0 + 12.0 * (i as f32 * SR / N as f32 / 440.0).log2();
                low[(p.round() as i32).rem_euclid(12) as usize] += s[i];
            }
        }
    }
    let t = low.iter().sum::<f32>().max(1e-6);
    let cor = |prof: &[f32; 12], r: usize| cor(prof, r) + 0.2 * low[r] / t;
    let mut all: Vec<(f32, String)> = (0..12)
        .flat_map(|r| [(cor(&MAJ, r), format!("{} major", NAME[r])), (cor(&MIN, r), format!("{} minor", NAME[r]))])
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    (all[0].1.clone(), all[0].0.clamp(0.0, 1.0))
}
