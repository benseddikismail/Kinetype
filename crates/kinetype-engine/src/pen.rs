//! Handwriting from any font.
//!
//! A font only stores outlines, not pen movement. We recover the movement:
//! rasterise the glyph, thin it to a skeleton, trace the skeleton into strokes
//! (joining strokes that continue straight through a crossing), order them the
//! way a hand would, and time them with the "two-thirds power law": hands slow
//! down in curves. The result is an *arrival time* for every pixel of the glyph.
//! Rendering at progress `p` shows the pixels whose arrival time is below `p`,
//! so the final frame is exactly the original glyph.
use crate::font::EM;
use tiny_skia::{FillRule, Paint, Path, Pixmap, Transform};

/// Field pixels per em unit (320 px per em).
const RES: f32 = 0.32;
const PAD: f32 = 4.0;
pub const PROFILE: usize = 48;

pub struct Pen {
    pub w: usize,
    pub h: usize,
    /// Arrival time per field pixel, 0..1.
    pub time: Vec<f32>,
    /// Field origin in glyph units.
    pub ox: f32,
    pub oy: f32,
    pub res: f32,
    /// Natural writing duration in seconds for a 1 em glyph.
    pub dur: f32,
    /// Pen speed (0..1) over normalised time; 0 while the pen is lifted.
    pub profile: [f32; PROFILE],
    pub strokes: usize,
}

type P = (f32, f32);

impl Pen {
    /// Emoji have no strokes, so they are coloured in: diagonal hatching, back
    /// and forth, the way one fills a shape with a felt pen.
    fn colouring(b: tiny_skia::Rect) -> Pen {
        const ROWS: f32 = 7.0;
        let res = 0.12;
        let (w, h) = ((b.width() * res) as usize + 2, (b.height() * res) as usize + 2);
        let time = (0..w * h)
            .map(|i| {
                let (u, v) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
                let (d, c) = ((u + v) / 2.0 * ROWS, (u - v + 1.0) / 2.0);
                let row = d.floor().min(ROWS - 1.0);
                (row + if row as i32 % 2 == 0 { c } else { 1.0 - c }) / ROWS
            })
            .collect();
        let profile = std::array::from_fn(|i| {
            let p = i as f32 / PROFILE as f32 * ROWS;
            0.25 + 0.7 * (p.fract() * std::f32::consts::PI).sin()
        });
        Pen { w, h, time, ox: b.left(), oy: b.top(), res, dur: 0.9, profile, strokes: 1 }
    }

    pub fn new(path: Option<&Path>) -> Pen {
        let empty = Pen { w: 0, h: 0, time: vec![], ox: 0.0, oy: 0.0, res: RES, dur: 0.04, profile: [0.0; PROFILE], strokes: 0 };
        let Some(path) = path else { return empty };
        let b = path.bounds();
        // Keep the field bounded for unusually large glyphs.
        let res = RES.min(700.0 / b.width().max(b.height()).max(1.0));
        let w = (b.width() * res + PAD * 2.0).ceil() as usize + 1;
        let h = (b.height() * res + PAD * 2.0).ceil() as usize + 1;
        let (ox, oy) = (b.left() - PAD / res, b.top() - PAD / res);
        let Some(mut pm) = Pixmap::new(w as u32, h as u32) else { return empty };
        let mut paint = Paint::default();
        paint.set_color_rgba8(0, 0, 0, 255);
        pm.fill_path(path, &paint, FillRule::Winding, Transform::from_row(res, 0.0, 0.0, res, -ox * res, -oy * res), None);
        let ink: Vec<bool> = pm.pixels().iter().map(|p| p.alpha() > 127).collect();
        if !ink.iter().any(|x| *x) {
            return empty;
        }
        let dist = distance(&ink, w, h);
        let mut sk = ink.clone();
        thin(&mut sk, w, h);
        let mut strokes = trace(&sk, &dist, w, h);
        order(&mut strokes);
        schedule(&strokes, &ink, &dist, w, h, ox, oy, res)
    }

    /// Arrival time at a point in glyph units (bilinear).
    #[inline]
    pub fn at(&self, x: f32, y: f32) -> f32 {
        let fx = ((x - self.ox) * self.res - 0.5).clamp(0.0, (self.w.max(2) - 2) as f32);
        let fy = ((y - self.oy) * self.res - 0.5).clamp(0.0, (self.h.max(2) - 2) as f32);
        let (i, j) = (fx as usize, fy as usize);
        let (u, v) = (fx - i as f32, fy - j as f32);
        let k = j * self.w + i;
        let t = &self.time;
        let (a, b, c, d) = (t[k], t[k + 1], t[k + self.w], t[k + self.w + 1]);
        // Across a stroke boundary times jump; interpolating there would flash.
        let (lo, hi) = (a.min(b).min(c).min(d), a.max(b).max(c).max(d));
        if hi - lo > 0.15 {
            return if v < 0.5 {
                if u < 0.5 {
                    a
                } else {
                    b
                }
            } else if u < 0.5 {
                c
            } else {
                d
            };
        }
        (a + (b - a) * u) * (1.0 - v) + (c + (d - c) * u) * v
    }
}

/// Exact Euclidean distance to the nearest non-ink pixel (Felzenszwalb).
fn distance(ink: &[bool], w: usize, h: usize) -> Vec<f32> {
    let mut f: Vec<f32> = ink.iter().map(|x| if *x { 1e9 } else { 0.0 }).collect();
    let n = w.max(h);
    let (mut v, mut z, mut line, mut out) = (vec![0usize; n], vec![0f32; n + 1], vec![0f32; n], vec![0f32; n]);
    let mut pass = |f: &mut Vec<f32>, len: usize, at: &dyn Fn(usize) -> usize| {
        for q in 0..len {
            line[q] = f[at(q)];
        }
        let mut k = 0;
        v[0] = 0;
        z[0] = f32::MIN;
        z[1] = f32::MAX;
        for q in 1..len {
            loop {
                let p = v[k];
                let s = ((line[q] + (q * q) as f32) - (line[p] + (p * p) as f32)) / (2 * (q - p)) as f32;
                if s <= z[k] && k > 0 {
                    k -= 1;
                } else {
                    k += 1;
                    v[k] = q;
                    z[k] = s;
                    z[k + 1] = f32::MAX;
                    break;
                }
            }
        }
        k = 0;
        for (q, o) in out.iter_mut().enumerate().take(len) {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - v[k] as f32;
            *o = d * d + line[v[k]];
        }
        for q in 0..len {
            f[at(q)] = out[q];
        }
    };
    for x in 0..w {
        pass(&mut f, h, &|y| y * w + x);
    }
    for y in 0..h {
        pass(&mut f, w, &|x| y * w + x);
    }
    f.iter().map(|x| x.sqrt()).collect()
}

/// Zhang-Suen thinning.
fn thin(s: &mut [bool], w: usize, h: usize) {
    let mut live: Vec<usize> = (0..w * h).filter(|i| s[*i]).collect();
    let mut kill = vec![];
    loop {
        let mut changed = false;
        for step in 0..2 {
            kill.clear();
            for &i in &live {
                let (x, y) = (i % w, i / w);
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    continue;
                }
                let n = ring(i, w).map(|j| s[j]);
                let b = n.iter().filter(|x| **x).count();
                if !(2..=6).contains(&b) {
                    continue;
                }
                let a = (0..8).filter(|k| !n[*k] && n[(k + 1) % 8]).count();
                if a != 1 {
                    continue;
                }
                let ok = if step == 0 {
                    !(n[0] && n[2] && n[4]) && !(n[2] && n[4] && n[6])
                } else {
                    !(n[0] && n[2] && n[6]) && !(n[0] && n[4] && n[6])
                };
                if ok {
                    kill.push(i);
                }
            }
            for &i in &kill {
                s[i] = false;
                changed = true;
            }
            live.retain(|i| s[*i]);
        }
        if !changed {
            break;
        }
    }
}

/// Neighbours clockwise from north.
fn ring(i: usize, w: usize) -> [usize; 8] {
    [i - w, i - w + 1, i + 1, i + w + 1, i + w, i + w - 1, i - 1, i - w - 1]
}

/// Neighbours where diagonals only count if no orthogonal pixel bridges them.
fn links(s: &[bool], i: usize, w: usize) -> Vec<usize> {
    let r = ring(i, w);
    let mut v = vec![];
    for k in 0..8 {
        if s[r[k]] && (k % 2 == 0 || (!s[r[k - 1]] && !s[r[(k + 1) % 8]])) {
            v.push(r[k]);
        }
    }
    v
}

struct Edge {
    pts: Vec<P>,
    a: usize,
    b: usize,
}

fn trace(s: &[bool], dist: &[f32], w: usize, h: usize) -> Vec<Vec<P>> {
    let n = w * h;
    let pos = |i: usize| ((i % w) as f32, (i / w) as f32);
    let px: Vec<usize> = (0..n).filter(|i| s[*i]).collect();
    let mut deg = vec![0usize; n];
    for &i in &px {
        deg[i] = links(s, i, w).len();
    }
    // Junction pixels cluster into one node each; endpoints are their own node.
    let mut node = vec![usize::MAX; n];
    let mut nodes: Vec<(P, f32, bool)> = vec![];
    for &i in &px {
        if deg[i] >= 3 && node[i] == usize::MAX {
            let id = nodes.len();
            let mut stack = vec![i];
            let mut c = vec![];
            node[i] = id;
            while let Some(j) = stack.pop() {
                c.push(j);
                for k in links(s, j, w) {
                    if deg[k] >= 3 && node[k] == usize::MAX {
                        node[k] = id;
                        stack.push(k);
                    }
                }
            }
            let m = c.len() as f32;
            let p = c.iter().fold((0.0, 0.0), |a, j| (a.0 + pos(*j).0 / m, a.1 + pos(*j).1 / m));
            let r = c.iter().map(|j| dist[*j]).fold(0.0, f32::max);
            nodes.push((p, r, true));
        } else if deg[i] <= 1 && node[i] == usize::MAX {
            node[i] = nodes.len();
            nodes.push((pos(i), dist[i], false));
        }
    }
    let mut seen = vec![false; n];
    let mut edges: Vec<Edge> = vec![];
    let mut out: Vec<Vec<P>> = vec![];
    for &i in &px {
        if node[i] == usize::MAX {
            continue;
        }
        if deg[i] == 0 {
            out.push(vec![pos(i)]);
            continue;
        }
        for j in links(s, i, w) {
            if node[j] != usize::MAX {
                // Two nodes touching directly.
                if node[j] != node[i] && i < j {
                    edges.push(Edge { pts: vec![nodes[node[i]].0, nodes[node[j]].0], a: node[i], b: node[j] });
                }
                continue;
            }
            if seen[j] {
                continue;
            }
            let mut pts = vec![nodes[node[i]].0];
            let (mut prev, mut cur) = (i, j);
            loop {
                seen[cur] = true;
                pts.push(pos(cur));
                let next = links(s, cur, w).into_iter().find(|k| *k != prev && (!seen[*k] || node[*k] != usize::MAX));
                match next {
                    Some(k) if node[k] != usize::MAX => {
                        pts.push(nodes[node[k]].0);
                        edges.push(Edge { pts, a: node[i], b: node[k] });
                        break;
                    }
                    Some(k) => {
                        prev = cur;
                        cur = k;
                    }
                    None => {
                        edges.push(Edge { pts, a: node[i], b: node[i] });
                        break;
                    }
                }
            }
        }
    }
    // Closed loops without any node ("o", "0").
    for &i in &px {
        if node[i] != usize::MAX || seen[i] {
            continue;
        }
        let mut pts = vec![];
        let mut cur = i;
        loop {
            seen[cur] = true;
            pts.push(pos(cur));
            match links(s, cur, w).into_iter().find(|k| !seen[*k]) {
                Some(k) => cur = k,
                None => break,
            }
        }
        if pts.len() > 2 {
            // Start near one o'clock and go counter-clockwise, like a written "o".
            let area: f32 = (0..pts.len())
                .map(|a| {
                    let (p, q) = (pts[a], pts[(a + 1) % pts.len()]);
                    p.0 * q.1 - q.0 * p.1
                })
                .sum();
            if area > 0.0 {
                pts.reverse();
            }
            let st =
                (0..pts.len()).min_by(|a, b| (pts[*a].1 - pts[*a].0 * 0.4).total_cmp(&(pts[*b].1 - pts[*b].0 * 0.4))).unwrap();
            pts.rotate_left(st);
            pts.push(pts[0]);
        }
        out.push(pts);
    }
    // Drop spurs: short branches that only exist because the outline has corners.
    let count =
        |edges: &Vec<Edge>, id: usize| edges.iter().filter(|e| e.a == id).count() + edges.iter().filter(|e| e.b == id).count();
    let mut i = 0;
    while i < edges.len() {
        let e = &edges[i];
        let (ja, jb) = (nodes[e.a].2, nodes[e.b].2);
        let spur = ja != jb && {
            let j = if ja { e.a } else { e.b };
            length(&e.pts) < nodes[j].1 * 1.35 && count(&edges, j) >= 3
        };
        if spur {
            edges.remove(i);
        } else {
            i += 1;
        }
    }
    // At each node, join the pairs of edges that continue most smoothly.
    let m = edges.len();
    let mut join = vec![[usize::MAX; 2]; m];
    for (id, nd) in nodes.iter().enumerate() {
        let mut ends = vec![];
        for (ei, e) in edges.iter().enumerate() {
            if e.a == id {
                ends.push((ei, 0usize));
            }
            if e.b == id {
                ends.push((ei, 1usize));
            }
        }
        if ends.len() < 2 {
            continue;
        }
        let tan = |(ei, side): (usize, usize)| {
            let p = &edges[ei].pts;
            let reach = ((nd.1 * 1.6).max(6.0) as usize).min(p.len() - 1);
            let (o, q) = if side == 0 { (p[0], p[reach]) } else { (p[p.len() - 1], p[p.len() - 1 - reach]) };
            unit((q.0 - o.0, q.1 - o.1))
        };
        let mut pairs = vec![];
        for a in 0..ends.len() {
            for b in a + 1..ends.len() {
                let (u, v) = (tan(ends[a]), tan(ends[b]));
                pairs.push((-(u.0 * v.0 + u.1 * v.1), a, b));
            }
        }
        pairs.sort_by(|x, y| y.0.total_cmp(&x.0));
        let mut used = vec![false; ends.len()];
        for (c, a, b) in pairs {
            if !used[a] && !used[b] && (c > 0.35 || ends.len() == 2) {
                used[a] = true;
                used[b] = true;
                join[ends[a].0][ends[a].1] = ends[b].0 * 2 + ends[b].1;
                join[ends[b].0][ends[b].1] = ends[a].0 * 2 + ends[a].1;
            }
        }
    }
    let mut used = vec![false; m];
    // Chains with a free end first, then pure cycles.
    for cyc in [false, true] {
        for e0 in 0..m {
            for side in 0..2 {
                if used[e0] || (!cyc && join[e0][side] != usize::MAX) {
                    continue;
                }
                let mut pts: Vec<P> = vec![];
                let (mut e, mut enter) = (e0, side);
                loop {
                    used[e] = true;
                    if enter == 0 {
                        pts.extend(&edges[e].pts);
                    } else {
                        pts.extend(edges[e].pts.iter().rev());
                    }
                    let nx = join[e][1 - enter];
                    if nx == usize::MAX || used[nx / 2] {
                        break;
                    }
                    e = nx / 2;
                    enter = nx % 2;
                }
                out.push(pts);
            }
        }
    }
    for s in &mut out {
        smooth(s);
        orient(s);
    }
    out
}

fn unit(v: P) -> P {
    let l = (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-6);
    (v.0 / l, v.1 / l)
}
fn length(p: &[P]) -> f32 {
    p.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).sum()
}

fn smooth(p: &mut Vec<P>) {
    for _ in 0..3 {
        let q = p.clone();
        for i in 1..p.len().saturating_sub(1) {
            let k = 3.min(i).min(p.len() - 1 - i);
            let n = (2 * k + 1) as f32;
            let s = q[i - k..=i + k].iter().fold((0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
            p[i] = (s.0 / n, s.1 / n);
        }
    }
}

/// Strokes run left to right, or top to bottom when they are mostly vertical.
fn orient(p: &mut [P]) {
    if p.len() < 2 {
        return;
    }
    let (a, b) = (p[0], p[p.len() - 1]);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    if dx.hypot(dy) < length(p) * 0.08 {
        return; // effectively closed: already oriented
    }
    let fwd = if dy.abs() > dx.abs() * 1.1 { dy > 0.0 } else { dx > 0.0 };
    if !fwd {
        p.reverse();
    }
}

/// Main strokes left to right; short bars and dots (t, f, i, j) afterwards.
fn order(s: &mut [Vec<P>]) {
    let longest = s.iter().map(|x| length(x)).fold(0.0, f32::max).max(1.0);
    let key = |p: &Vec<P>| {
        let l = length(p);
        let x = p.iter().map(|q| q.0).fold(f32::MAX, f32::min);
        let (a, b) = (p[0], p[p.len() - 1]);
        let flat = (b.0 - a.0).abs() > (b.1 - a.1).abs() * 2.0 && l < (b.0 - a.0).abs() * 1.15;
        let late = if l < longest * 0.22 {
            2.0
        } else if flat && s_len_gt1(longest, l) {
            1.0
        } else {
            0.0
        };
        late * 1e5 + x + a.1 * 0.15
    };
    s.sort_by(|a, b| key(a).total_cmp(&key(b)));
}
fn s_len_gt1(longest: f32, l: f32) -> bool {
    l < longest * 0.98
}

#[allow(clippy::too_many_arguments)]
fn schedule(strokes: &[Vec<P>], ink: &[bool], dist: &[f32], w: usize, h: usize, ox: f32, oy: f32, res: f32) -> Pen {
    const V: f32 = 3.4; // em per second at full speed
    let em = EM * res;
    let mut time = vec![f32::MAX; w * h];
    let mut t = 0.0f32;
    let mut speed: Vec<(f32, f32, f32)> = vec![]; // (t0, t1, speed)
    let mut last: Option<P> = None;
    for s in strokes {
        if let Some(l) = last {
            t += 0.035 + (s[0].0 - l.0).hypot(s[0].1 - l.1) / em / (V * 2.2);
        }
        last = s.last().copied();
        let total = length(s);
        let mut run = 0.0;
        for i in 0..s.len() {
            let p = s[i];
            // Turning angle over a small window gives curvature.
            let k = 6;
            let (a, b) = (s[i.saturating_sub(k)], s[(i + k).min(s.len() - 1)]);
            let (u, v) = (unit((p.0 - a.0, p.1 - a.1)), unit((b.0 - p.0, b.1 - p.1)));
            let turn = if i >= 2 && i + 2 < s.len() { (u.0 * v.0 + u.1 * v.1).clamp(-1.0, 1.0).acos() } else { 0.0 };
            let curve = turn / (k as f32 / em) / 12.0;
            let mut sp = 1.0 / (1.0 + curve).powf(0.6);
            // Ease in and out of each stroke.
            let ramp = (total * 0.25).clamp(1.0, em * 0.12);
            sp *= 0.45 + 0.55 * (run / ramp).min(1.0) * ((total - run) / ramp).clamp(0.0, 1.0);
            let step = if i + 1 < s.len() { (s[i + 1].0 - p.0).hypot(s[i + 1].1 - p.1) } else { 0.0 };
            let per_px = 1.0 / (em * V * sp);
            let (xi, yi) = ((p.0.round() as usize).min(w - 1), (p.1.round() as usize).min(h - 1));
            let r = dist[yi * w + xi] * 1.18 + 1.5;
            let ri = r.ceil() as isize;
            for dy in -ri..=ri {
                for dx in -ri..=ri {
                    let d = (dx as f32).hypot(dy as f32);
                    let (x, y) = (xi as isize + dx, yi as isize + dy);
                    if d <= r && x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
                        let c = &mut time[y as usize * w + x as usize];
                        *c = c.min(t + d * per_px);
                    }
                }
            }
            let dt = step * per_px;
            if dt > 0.0 {
                speed.push((t, t + dt, sp));
            }
            t += dt;
            run += step;
        }
        if s.len() < 4 {
            speed.push((t, t + 0.03, 0.7)); // a dot still makes a tap
            t += 0.03;
        }
    }
    // Ink no stroke covered (sharp corners) follows its nearest covered pixel.
    let mut queue: std::collections::VecDeque<usize> = (0..w * h).filter(|i| time[*i] < f32::MAX).collect();
    while let Some(i) = queue.pop_front() {
        let (x, y) = (i % w, i / w);
        for (dx, dy) in [(0i32, 1i32), (1, 0), (0, -1), (-1, 0)] {
            let (a, b) = (x as i32 + dx, y as i32 + dy);
            if a < 0 || b < 0 || a as usize >= w || b as usize >= h {
                continue;
            }
            let j = b as usize * w + a as usize;
            if time[j] == f32::MAX {
                time[j] = time[i] + if ink[j] { 0.0015 } else { 0.0 };
                queue.push_back(j);
            }
        }
    }
    let end = (0..w * h).filter(|i| ink[*i]).map(|i| time[i]).fold(t, f32::max).max(0.02);
    for v in &mut time {
        *v = (*v / end).min(1.0);
    }
    let mut profile = [0.0f32; PROFILE];
    for (i, p) in profile.iter_mut().enumerate() {
        let (a, b) = (i as f32 / PROFILE as f32 * end, (i + 1) as f32 / PROFILE as f32 * end);
        for s in &speed {
            let ov = (s.1.min(b) - s.0.max(a)).max(0.0);
            *p += s.2 * ov / (b - a);
        }
    }
    Pen { w, h, time, ox, oy, res, dur: end, profile, strokes: strokes.len() }
}

pub fn get(font: &crate::font::Font, gid: u16, weight: u16) -> std::sync::Arc<Pen> {
    if let Some(p) = font.pens.read().unwrap().get(&(gid, weight)) {
        return p.clone();
    }
    let o = font.outline(gid, weight);
    let p = std::sync::Arc::new(match (&o.color, &o.path) {
        (Some(_), Some(p)) => Pen::colouring(p.bounds()),
        _ => Pen::new(o.path.as_ref()),
    });
    font.pens.write().unwrap().insert((gid, weight), p.clone());
    p
}
