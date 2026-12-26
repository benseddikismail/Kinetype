//! Letters as solid objects: real outlines, real collisions. The simulation runs
//! once while the scene is built and is baked into ordinary animation tracks, so
//! rendering stays a pure function of time. Every contact is reported with its
//! strength, which is where the collision sounds come from.
use crate::font::{Glyph, Layout, EM};
use crate::ir::rnd;
use rapier2d::prelude::*;
use serde::{Deserialize, Serialize};
use tiny_skia::{Path, PathSegment};

/// The solver is tuned for objects around one metre: 100 design units = 1 m.
const M: f32 = 0.01;
const DT: f32 = 1.0 / 240.0;
/// Samples per second in the result.
const RATE: usize = 60;

#[derive(Deserialize, Clone)]
pub struct Body {
    /// Seconds until the body is released.
    #[serde(default)]
    pub delay: f32,
    /// Offset of the start position from the body's place in the text.
    #[serde(default)]
    pub at: [f32; 2],
    #[serde(default)]
    pub rot: f32,
    #[serde(default)]
    pub vel: [f32; 2],
    #[serde(default)]
    pub spin: f32,
    /// Bodies that never move act as obstacles.
    #[serde(default)]
    pub fixed: bool,
}

#[derive(Deserialize, Clone)]
pub struct World {
    pub duration: f32,
    pub gravity: [f32; 2],
    pub bounce: f32,
    pub friction: f32,
    /// Limits of the box around the letters: left, top, right, bottom (null = open).
    pub walls: [Option<f32>; 4],
    /// Position and scale of the text in the frame.
    pub pos: [f32; 2],
    pub scale: f32,
    pub bodies: Vec<Body>,
    /// Bodies pass through each other and only meet the walls. For shards.
    #[serde(default)]
    pub ghosts: bool,
    /// The floor gives way at this time.
    #[serde(default)]
    pub open: Option<f32>,
    /// Heavy balls thrown at the text: x, y, vx, vy, radius, time.
    #[serde(default)]
    pub balls: Vec<[f32; 6]>,
}

#[derive(Serialize)]
pub struct Hit {
    pub t: f32,
    pub body: usize,
    /// 0..1, how hard.
    pub force: f32,
    pub x: f32,
}

#[derive(Serialize)]
pub struct Baked {
    pub rate: usize,
    /// Per body, per sample: x, y (offset from its place) and rotation in degrees.
    pub paths: Vec<Vec<[f32; 3]>>,
    pub balls: Vec<Vec<[f32; 3]>>,
    pub hits: Vec<Hit>,
    /// Relative size of each body, 0..1.
    pub mass: Vec<f32>,
}

pub type Poly = Vec<[f32; 2]>;

/// Flatten a path to closed polygons.
pub fn flatten(p: &Path, tol: f32) -> Vec<Poly> {
    let mut out: Vec<Poly> = vec![];
    let mut cur: Poly = vec![];
    let mut last = [0.0f32; 2];
    for s in p.segments() {
        match s {
            PathSegment::MoveTo(a) => {
                if cur.len() > 2 {
                    out.push(std::mem::take(&mut cur));
                }
                cur = vec![[a.x, a.y]];
                last = [a.x, a.y];
            }
            PathSegment::LineTo(a) => {
                cur.push([a.x, a.y]);
                last = [a.x, a.y];
            }
            PathSegment::QuadTo(c, e) => {
                let d = (last[0] - 2.0 * c.x + e.x).hypot(last[1] - 2.0 * c.y + e.y);
                let n = ((d / (4.0 * tol)).sqrt().ceil() as usize).clamp(1, 24);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    cur.push([
                        u * u * last[0] + 2.0 * u * t * c.x + t * t * e.x,
                        u * u * last[1] + 2.0 * u * t * c.y + t * t * e.y,
                    ]);
                }
                last = [e.x, e.y];
            }
            PathSegment::CubicTo(a, b, e) => {
                let d = (last[0] - 2.0 * a.x + b.x)
                    .hypot(last[1] - 2.0 * a.y + b.y)
                    .max((a.x - 2.0 * b.x + e.x).hypot(a.y - 2.0 * b.y + e.y));
                let n = ((d * 0.75 / tol).sqrt().ceil() as usize).clamp(1, 24);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    let u = 1.0 - t;
                    let f = |p: f32, q: f32, r: f32, s: f32| {
                        u * u * u * p + 3.0 * u * u * t * q + 3.0 * u * t * t * r + t * t * t * s
                    };
                    cur.push([f(last[0], a.x, b.x, e.x), f(last[1], a.y, b.y, e.y)]);
                }
                last = [e.x, e.y];
            }
            PathSegment::Close => {}
        }
    }
    if cur.len() > 2 {
        out.push(cur);
    }
    out
}

pub fn glyph_polys(g: &Glyph, tol: f32) -> Vec<Poly> {
    let Some(p) = &g.font.outline(g.gid, g.weight).path else { return vec![] };
    let k = g.size / EM;
    let mut v = flatten(p, tol / k.max(1e-6));
    for q in v.iter_mut().flatten() {
        *q = [q[0] * k + g.x, q[1] * k + g.y];
    }
    v
}

fn area(p: &Poly) -> f32 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f32>()
        / 2.0
}

/// Collision shape of some polygons, relative to `c`.
fn shape(polys: &[Poly], c: [f32; 2], s: f32) -> Option<SharedShape> {
    let v = |p: &[f32; 2]| Vector::new((p[0] - c[0]) * s, (p[1] - c[1]) * s);
    let mut parts = vec![];
    for p in polys {
        let a = area(p).abs();
        // Skip counters: a hole lies inside a larger contour.
        let hole = polys.iter().any(|q| !std::ptr::eq(p, q) && area(q).abs() > a && inside(q, p[0]));
        if hole || a < 1.0 {
            continue;
        }
        let pts: Vec<Vector> = p.iter().map(v).collect();
        let hull = SharedShape::convex_hull(&pts)?;
        let full = hull.mass_properties(1.0).mass();
        // Letters such as C or L need their hollow; an I or O does not.
        if a * s * s < full * 0.86 && p.len() >= 6 {
            let n = pts.len() as u32;
            let idx: Vec<[u32; 2]> = (0..n).map(|i| [i, (i + 1) % n]).collect();
            let par =
                rapier2d::parry::transformation::vhacd::VHACDParameters { concavity: 0.03, resolution: 48, ..Default::default() };
            let d = SharedShape::convex_decomposition_with_params(&pts, &idx, &par);
            match d.as_compound() {
                Some(c) => parts.extend(c.shapes().iter().cloned()),
                None => parts.push((Pose::IDENTITY, hull)),
            }
        } else {
            parts.push((Pose::IDENTITY, hull));
        }
    }
    match parts.len() {
        0 => None,
        1 => Some(parts.pop().unwrap().1),
        _ => Some(SharedShape::compound(parts)),
    }
}

fn inside(p: &Poly, q: [f32; 2]) -> bool {
    let mut c = false;
    let mut j = p.len() - 1;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[j]);
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
        j = i;
    }
    c
}

/// `items`: polygons and pivot of each body, in text units.
pub fn simulate(items: &[(Vec<Poly>, [f32; 2])], w: &World) -> Baked {
    let mut bodies = RigidBodySet::new();
    let mut cols = ColliderSet::new();
    let s = M * w.scale;
    let g = Vector::new(w.gravity[0] * M, w.gravity[1] * M);
    let mut floor = None;
    for (i, lim) in w.walls.iter().enumerate() {
        let Some(l) = lim else { continue };
        let (n, p) = match i {
            0 => (Vector::new(1.0, 0.0), Vector::new(l * M, 0.0)),
            1 => (Vector::new(0.0, 1.0), Vector::new(0.0, l * M)),
            2 => (Vector::new(-1.0, 0.0), Vector::new(l * M, 0.0)),
            _ => (Vector::new(0.0, -1.0), Vector::new(0.0, l * M)),
        };
        let h = cols.insert(
            ColliderBuilder::new(SharedShape::new(rapier2d::parry::shape::HalfSpace::new(n)))
                .translation(p)
                .friction(w.friction)
                .restitution(w.bounce),
        );
        if i == 3 {
            floor = Some(h);
        }
    }
    let groups = if w.ghosts {
        InteractionGroups::new(Group::GROUP_2, !Group::GROUP_2, InteractionTestMode::And)
    } else {
        InteractionGroups::all()
    };
    let mut hs = vec![];
    let mut mass = vec![];
    let idle = Body { delay: 0.0, at: [0.0; 2], rot: 0.0, vel: [0.0; 2], spin: 0.0, fixed: true };
    for (i, (polys, c)) in items.iter().enumerate() {
        let b = w.bodies.get(i).unwrap_or(&idle);
        let home = Vector::new((w.pos[0] + (c[0] + b.at[0]) * w.scale) * M, (w.pos[1] + (c[1] + b.at[1]) * w.scale) * M);
        let kind = if b.fixed || b.delay > 0.0 { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::dynamic() };
        let mut rb = kind.translation(home).rotation(b.rot.to_radians()).ccd_enabled(true).angular_damping(0.25);
        if b.delay <= 0.0 {
            rb = rb.linvel(Vector::new(b.vel[0] * M, b.vel[1] * M)).angvel(b.spin.to_radians());
        }
        let h = bodies.insert(rb);
        if let Some(sh) = shape(polys, *c, s) {
            cols.insert_with_parent(
                ColliderBuilder::new(sh)
                    .restitution(w.bounce)
                    .friction(w.friction)
                    .density(1.0)
                    .collision_groups(groups)
                    .enabled(b.fixed || b.delay <= 0.0),
                h,
                &mut bodies,
            );
        }
        mass.push(polys.iter().map(area).sum::<f32>().abs() * w.scale * w.scale);
        hs.push(h);
    }
    let bs: Vec<_> = w
        .balls
        .iter()
        .map(|b| {
            let h = bodies.insert(
                RigidBodyBuilder::fixed().translation(Vector::new(b[0] * M, b[1] * M)).ccd_enabled(true).gravity_scale(0.12),
            );
            cols.insert_with_parent(
                ColliderBuilder::ball(b[4] * M).restitution(0.4).friction(0.4).density(120.0).sensor(b[5] > 0.0),
                h,
                &mut bodies,
            );
            h
        })
        .collect();

    let par = IntegrationParameters { dt: DT, ..Default::default() };
    let (mut pipe, mut isl, mut bp, mut np) =
        (PhysicsPipeline::new(), IslandManager::new(), DefaultBroadPhase::new(), NarrowPhase::new());
    let (mut ij, mut mj, mut soft, mut ccd) =
        (ImpulseJointSet::new(), MultibodyJointSet::new(), SoftBodySet::new(), CCDSolver::new());
    let steps = (w.duration / DT).ceil() as usize;
    let each = (1.0 / DT) as usize / RATE;
    let mut paths = vec![Vec::with_capacity(steps / each + 2); items.len()];
    let mut balls = vec![vec![]; bs.len()];
    let mut hits = vec![];
    let mut turn: Vec<(f32, f32)> = hs.iter().chain(&bs).map(|h| (bodies[*h].rotation().angle(), 0.0)).collect();
    let big = mass.iter().cloned().fold(1.0, f32::max);
    for step in 0..=steps {
        let t = step as f32 * DT;
        if w.open.is_some_and(|o| t >= o) {
            if let Some(f) = floor.take() {
                cols.remove(f, &mut isl, &mut bodies, &mut soft, true);
                for h in &hs {
                    bodies[*h].wake_up(true);
                }
            }
        }
        for (i, h) in hs.iter().enumerate() {
            let Some(b) = w.bodies.get(i) else { continue };
            if !b.fixed && b.delay > 0.0 && t >= b.delay && t < b.delay + DT {
                let r = &mut bodies[*h];
                r.set_body_type(RigidBodyType::Dynamic, true);
                r.set_linvel(Vector::new(b.vel[0] * M, b.vel[1] * M), true);
                r.set_angvel(b.spin.to_radians(), true);
                // Waiting letters are not in the way until they are let go.
                for c in r.colliders().to_vec() {
                    cols[c].set_enabled(true);
                }
            }
        }
        for (b, h) in w.balls.iter().zip(&bs) {
            if t >= b[5] && t < b[5] + DT {
                let r = &mut bodies[*h];
                r.set_body_type(RigidBodyType::Dynamic, true);
                r.set_linvel(Vector::new(b[2] * M, b[3] * M), true);
                let c: Vec<_> = r.colliders().to_vec();
                for c in c {
                    cols[c].set_sensor(false);
                }
            }
        }
        // Rotation is reported modulo a turn; unwrap it so letters do not flip back.
        for (h, u) in hs.iter().chain(&bs).zip(&mut turn) {
            let a = bodies[*h].rotation().angle();
            let mut d = a - u.0;
            if d > std::f32::consts::PI {
                d -= std::f32::consts::TAU
            } else if d < -std::f32::consts::PI {
                d += std::f32::consts::TAU
            }
            *u = (a, u.1 + d);
        }
        if step % each == 0 {
            for (i, h) in hs.iter().enumerate() {
                let p = bodies[*h].translation();
                let c = items[i].1;
                let r0 = w.bodies.get(i).map_or(0.0, |b| b.rot);
                paths[i].push([
                    (p.x / M - w.pos[0]) / w.scale - c[0],
                    (p.y / M - w.pos[1]) / w.scale - c[1],
                    r0 + turn[i].1.to_degrees(),
                ]);
            }
            for (i, h) in bs.iter().enumerate() {
                let p = bodies[*h].translation();
                balls[i].push([p.x / M, p.y / M, turn[hs.len() + i].1.to_degrees()]);
            }
        }
        let before: Vec<Vector> = hs.iter().map(|h| bodies[*h].linvel()).collect();
        pipe.step(g, &par, &mut isl, &mut bp, &mut np, &mut bodies, &mut cols, &mut ij, &mut mj, &mut soft, &mut ccd, &(), &());
        for (i, h) in hs.iter().enumerate() {
            let r = &bodies[*h];
            if !r.is_dynamic() || before[i] == Vector::ZERO && r.linvel().length() < 0.4 {
                continue;
            }
            // Any change of velocity that gravity does not explain is a contact.
            let dv = (r.linvel() - before[i] - g * DT).length();
            if dv > 0.9 {
                let f = (dv / 14.0).min(1.0) * (0.45 + 0.55 * (mass[i] / big).sqrt());
                hits.push(Hit { t: t + DT, body: i, force: f, x: r.translation().x / M });
            }
        }
    }
    Baked { rate: RATE, paths, balls, hits, mass: mass.iter().map(|m| m / big).collect() }
}

/// Bodies for the characters of a text.
pub fn letters(l: &Layout) -> Vec<(Vec<Poly>, [f32; 2])> {
    let mut v: Vec<(Vec<Poly>, [f32; 2])> =
        l.chars.iter().map(|r| (vec![], [(r.x0 + r.x1) / 2.0, (r.y0 + r.y1) / 2.0])).collect();
    for g in &l.glyphs {
        let mut p = glyph_polys(g, 1.2);
        if g.font.is_color {
            // An emoji is mostly round; its picture frame is not.
            for q in &mut p {
                let (cx, cy) = (q.iter().map(|a| a[0]).sum::<f32>() / 4.0, q.iter().map(|a| a[1]).sum::<f32>() / 4.0);
                let r = (q[0][0] - cx).abs().min((q[0][1] - cy).abs()) * 0.96;
                *q = (0..16)
                    .map(|i| {
                        let a = i as f32 / 16.0 * std::f32::consts::TAU;
                        [cx + r * a.cos(), cy + r * a.sin()]
                    })
                    .collect();
            }
        }
        v[g.ch].0.extend(p);
    }
    v
}

#[derive(Serialize)]
pub struct Shard {
    pub polys: Vec<Poly>,
    pub center: [f32; 2],
    pub ch: usize,
    /// Glyph index when the shard is cut from an emoji.
    pub emoji: Option<usize>,
    pub area: f32,
}

/// Break the letters into pieces along Voronoi cells. Cells are smaller near
/// `from`, the way glass breaks around the point of impact.
pub fn fracture(l: &Layout, per_char: f32, from: [f32; 2], seed: u32) -> Vec<Shard> {
    let mut out = vec![];
    for (gi, g) in l.glyphs.iter().enumerate() {
        let polys = glyph_polys(g, 0.35);
        if polys.is_empty() {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in polys.iter().flatten() {
            x0 = x0.min(p[0]);
            y0 = y0.min(p[1]);
            x1 = x1.max(p[0]);
            y1 = y1.max(p[1]);
        }
        let near =
            1.0 - (((x0 + x1) / 2.0 - from[0]).hypot((y0 + y1) / 2.0 - from[1]) / (l.bbox.x1 - l.bbox.x0).max(1.0)).min(1.0);
        let n = ((per_char * (0.7 + 0.8 * near)) as usize).clamp(2, 60);
        // Best-candidate sampling spreads the seeds evenly but not regularly.
        let mut pts: Vec<[f32; 2]> = vec![];
        for i in 0..n {
            let mut best = ([0.0; 2], -1.0);
            for c in 0..8 {
                let s = seed ^ (gi as u32 * 7919 + i as u32 * 104729 + c);
                let q = [x0 + (x1 - x0) * rnd(s, 1), y0 + (y1 - y0) * rnd(s, 2)];
                let d = pts.iter().map(|p| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f32::MAX, f32::min);
                if d > best.1 {
                    best = (q, d);
                }
            }
            pts.push(best.0);
        }
        for i in 0..n {
            let mut cut = polys.clone();
            for j in 0..n {
                if i == j {
                    continue;
                }
                // Keep the side of the bisector that is closer to seed i.
                let (a, b) = (pts[i], pts[j]);
                let nrm = [b[0] - a[0], b[1] - a[1]];
                let d = ((b[0] * b[0] + b[1] * b[1]) - (a[0] * a[0] + a[1] * a[1])) / 2.0;
                for p in &mut cut {
                    *p = clip(p, nrm, d);
                }
                cut.retain(|p| p.len() > 2);
                if cut.is_empty() {
                    break;
                }
            }
            let ar = cut.iter().map(area).sum::<f32>().abs();
            if ar < 3.0 {
                continue;
            }
            let (mut a0, mut b0, mut a1, mut b1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
            for p in cut.iter().flatten() {
                a0 = a0.min(p[0]);
                b0 = b0.min(p[1]);
                a1 = a1.max(p[0]);
                b1 = b1.max(p[1]);
            }
            out.push(Shard {
                polys: cut,
                center: [(a0 + a1) / 2.0, (b0 + b1) / 2.0],
                ch: g.ch,
                emoji: g.font.is_color.then_some(gi),
                area: ar,
            });
        }
    }
    out
}

/// Sutherland-Hodgman against the half plane n.x <= d.
fn clip(p: &Poly, n: [f32; 2], d: f32) -> Poly {
    let mut out = Vec::with_capacity(p.len() + 2);
    let e = |q: &[f32; 2]| q[0] * n[0] + q[1] * n[1] - d;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (u, v) = (e(&a), e(&b));
        if u <= 0.0 {
            out.push(a);
        }
        if (u < 0.0 && v > 0.0) || (u > 0.0 && v < 0.0) {
            let t = u / (u - v);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}
