//! Orthographic projection with feature-edge extraction, exact hidden-line removal,
//! chain merging and circle/arc recognition.

use chigui_core::entity::{Entity, Geom};
use chigui_core::geom::Pt;
use crate::mesh::Mesh;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewKind {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
}

impl ViewKind {
    pub fn parse(s: &str) -> Option<ViewKind> {
        match s.trim().to_ascii_lowercase().as_str() {
            "front" => Some(ViewKind::Front),
            "back" | "rear" => Some(ViewKind::Back),
            "left" => Some(ViewKind::Left),
            "right" => Some(ViewKind::Right),
            "top" | "plan" => Some(ViewKind::Top),
            "bottom" => Some(ViewKind::Bottom),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            ViewKind::Front => "FRONT",
            ViewKind::Back => "BACK",
            ViewKind::Left => "LEFT",
            ViewKind::Right => "RIGHT",
            ViewKind::Top => "TOP",
            ViewKind::Bottom => "BOTTOM",
        }
    }
    fn uvz(self, p: [f64; 3]) -> (Pt, f64) {
        match self {
            ViewKind::Front => (Pt::new(p[0], p[2]), p[1]),
            ViewKind::Back => (Pt::new(-p[0], p[2]), -p[1]),
            ViewKind::Right => (Pt::new(p[1], p[2]), p[0]),
            ViewKind::Left => (Pt::new(-p[1], p[2]), -p[0]),
            // Depth grows away from the viewer. Top looks down from +Z (so higher Z is
            // nearer and must have smaller depth); Bottom looks up from -Z.
            ViewKind::Top => (Pt::new(p[0], p[1]), -p[2]),
            ViewKind::Bottom => (Pt::new(p[0], -p[1]), p[2]),
        }
    }
    fn eye(self) -> [f64; 3] {
        match self {
            ViewKind::Front => [0.0, 1.0, 0.0],
            ViewKind::Back => [0.0, -1.0, 0.0],
            ViewKind::Right => [1.0, 0.0, 0.0],
            ViewKind::Left => [-1.0, 0.0, 0.0],
            ViewKind::Top => [0.0, 0.0, 1.0],
            ViewKind::Bottom => [0.0, 0.0, -1.0],
        }
    }
}

pub struct ProjectOptions {
    pub view: ViewKind,
    pub feature_deg: f64,
    pub hlr: bool,
}

impl ProjectOptions {
    pub fn new(view: ViewKind) -> ProjectOptions {
        ProjectOptions { view, feature_deg: 22.0, hlr: true }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

struct Tri {
    p: [Pt; 3],
    z: [f64; 3],
    min: Pt,
    max: Pt,
}

/// Project all meshes of the scene for one view.
pub fn project_meshes(meshes: &[Mesh], opts: &ProjectOptions) -> Vec<Entity> {
    let view = opts.view;
    let eye = view.eye();
    let mut segments: Vec<(Pt, f64, Pt, f64)> = Vec::new(); // (u,v,d) start -> end
    let mut tris2d: Vec<Tri> = Vec::new();
    let cos_thresh = opts.feature_deg.to_radians().cos();

    for mesh in meshes {
        if mesh.verts.is_empty() || mesh.tris.is_empty() {
            continue;
        }
        // Weld vertices by quantized position.
        let mut weld: HashMap<(i64, i64, i64), usize> = HashMap::new();
        let mut remap: Vec<usize> = Vec::with_capacity(mesh.verts.len());
        let mut verts: Vec<[f64; 3]> = Vec::new();
        for v in &mesh.verts {
            let key = ((v[0] * 1000.0).round() as i64, (v[1] * 1000.0).round() as i64, (v[2] * 1000.0).round() as i64);
            let id = *weld.entry(key).or_insert_with(|| {
                verts.push(*v);
                verts.len() - 1
            });
            remap.push(id);
        }
        let mut tris: Vec<[usize; 3]> = Vec::new();
        let mut normals: Vec<[f64; 3]> = Vec::new();
        for t in &mesh.tris {
            let (a, b, c) = (remap[t[0]], remap[t[1]], remap[t[2]]);
            if a == b || b == c || a == c {
                continue;
            }
            let n = cross(sub(verts[b], verts[a]), sub(verts[c], verts[a]));
            let nl = norm(n);
            if nl < 1e-12 {
                continue;
            }
            let nn = [n[0] / nl, n[1] / nl, n[2] / nl];
            tris.push([a, b, c]);
            normals.push(nn);
            let (p0, z0) = view.uvz(verts[a]);
            let (p1, z1) = view.uvz(verts[b]);
            let (p2, z2) = view.uvz(verts[c]);
            let min = Pt::new(p0.x.min(p1.x).min(p2.x), p0.y.min(p1.y).min(p2.y));
            let max = Pt::new(p0.x.max(p1.x).max(p2.x), p0.y.max(p1.y).max(p2.y));
            if (max.x - min.x) * (max.y - min.y) > 1e-12 || ((p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y)).abs() > 1e-9 {
                tris2d.push(Tri { p: [p0, p1, p2], z: [z0, z1, z2], min, max });
            }
        }
        // Edge adjacency.
        let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (ti, t) in tris.iter().enumerate() {
            for k in 0..3 {
                let a = t[k];
                let b = t[(k + 1) % 3];
                let key = if a < b { (a, b) } else { (b, a) };
                edges.entry(key).or_default().push(ti);
            }
        }
        for (key, adj) in &edges {
            let mut keep = false;
            if adj.len() == 1 {
                keep = true;
            } else if adj.len() >= 2 {
                let n0 = normals[adj[0]];
                let c = dot(n0, normals[adj[1]]);
                if c < cos_thresh {
                    keep = true;
                }
                if !keep {
                    let s0 = dot(n0, eye);
                    for &ti in &adj[1..] {
                        let s1 = dot(normals[ti], eye);
                        if (s0 > 1e-9 && s1 < -1e-9) || (s0 < -1e-9 && s1 > 1e-9) || (s0.abs() <= 1e-9 && s1.abs() > 1e-9) || (s1.abs() <= 1e-9 && s0.abs() > 1e-9) {
                            keep = true;
                            break;
                        }
                    }
                }
            }
            if keep {
                let (p0, d0) = view.uvz(verts[key.0]);
                let (p1, d1) = view.uvz(verts[key.1]);
                if p0.dist(p1) > 1e-7 {
                    segments.push((p0, d0, p1, d1));
                }
            }
        }
    }

    let visible: Vec<(Pt, Pt)> = if opts.hlr && !tris2d.is_empty() {
        hlr_visible(&segments, &tris2d)
    } else {
        segments.iter().map(|s| (s.0, s.2)).collect()
    };
    // Coincident edges from opposite faces / merged solids (e.g. the top and
    // bottom rims of a thin plate) project onto the same 2D segment. Keep one.
    let visible = dedup_segments(visible);
    let chains = merge_chains(&visible);
    let mut out = Vec::new();
    for ch in chains {
        if ch.len() < 2 {
            continue;
        }
        let simplified = simplify_collinear(&ch);
        if simplified.len() == 2 {
            out.push(Entity::new(Geom::Line { a: simplified[0], b: simplified[1] }));
            continue;
        }
        let closed = simplified.len() >= 4 && simplified[0].dist(simplified[simplified.len() - 1]) < 1e-4;
        let pts = if closed { simplified[..simplified.len() - 1].to_vec() } else { simplified.clone() };
        if closed {
            if is_round_path(&pts, true) {
                if let Some((c, r)) = fit_circle(&pts) {
                    out.push(Entity::new(Geom::Circle { center: c, r }));
                    continue;
                }
            }
            out.push(Entity::new(Geom::Polyline { pts, closed: true }));
        } else if pts.len() >= 4 && is_round_path(&pts, false) {
            if let Some((c, r)) = fit_circle(&pts) {
                let a = pts[0].sub(c);
                let b = pts[pts.len() - 1].sub(c);
                let a0 = a.y.atan2(a.x);
                let a1 = b.y.atan2(b.x);
                // Determine sweep direction relative to center.
                let mut signed = 0.0;
                let mut prev = a0;
                for p in pts.iter().skip(1) {
                    let ang = (p.y - c.y).atan2(p.x - c.x);
                    let mut dlt = ang - prev;
                    while dlt > std::f64::consts::PI {
                        dlt -= 2.0 * std::f64::consts::PI;
                    }
                    while dlt < -std::f64::consts::PI {
                        dlt += 2.0 * std::f64::consts::PI;
                    }
                    signed += dlt;
                    prev = ang;
                }
                let (start, end) = if signed >= 0.0 {
                    (a0.to_degrees(), a1.to_degrees())
                } else {
                    (a1.to_degrees(), a0.to_degrees())
                };
                if (end - start).rem_euclid(360.0) > 0.5 {
                    out.push(Entity::new(Geom::Arc { center: c, r, start, end }));
                    continue;
                }
            }
            out.push(Entity::new(Geom::Polyline { pts, closed: false }));
        } else {
            out.push(Entity::new(Geom::Polyline { pts, closed: false }));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// HLR
// ---------------------------------------------------------------------------

fn dedup_segments(segs: Vec<(Pt, Pt)>) -> Vec<(Pt, Pt)> {
    let key = |p: Pt| -> (i64, i64) { ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64) };
    let mut seen: std::collections::HashSet<((i64, i64), (i64, i64))> = std::collections::HashSet::new();
    segs.into_iter()
        .filter(|&(a, b)| {
            let ka = key(a);
            let kb = key(b);
            let k = if ka <= kb { (ka, kb) } else { (kb, ka) };
            seen.insert(k)
        })
        .collect()
}

fn hlr_visible(segs: &[(Pt, f64, Pt, f64)], tris: &[Tri]) -> Vec<(Pt, Pt)> {
    let mut gmin = Pt::new(f64::INFINITY, f64::INFINITY);
    let mut gmax = Pt::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for t in tris {
        gmin.x = gmin.x.min(t.min.x);
        gmin.y = gmin.y.min(t.min.y);
        gmax.x = gmax.x.max(t.max.x);
        gmax.y = gmax.y.max(t.max.y);
    }
    let span_x = (gmax.x - gmin.x).max(1e-6);
    let span_y = (gmax.y - gmin.y).max(1e-6);
    let eps_depth = 1e-4 * (span_x.max(span_y) * 1e-3).max(1.0);
    let ncell = 40usize;
    let mut grid: Vec<Vec<usize>> = vec![Vec::new(); ncell * ncell];
    let cell_of = |x: f64, y: f64| -> (usize, usize) {
        let cx = (((x - gmin.x) / span_x) * ncell as f64).floor().clamp(0.0, (ncell - 1) as f64) as usize;
        let cy = (((y - gmin.y) / span_y) * ncell as f64).floor().clamp(0.0, (ncell - 1) as f64) as usize;
        (cx, cy)
    };
    for (ti, t) in tris.iter().enumerate() {
        let (x0, y0) = cell_of(t.min.x, t.min.y);
        let (x1, y1) = cell_of(t.max.x, t.max.y);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                grid[cy * ncell + cx].push(ti);
            }
        }
    }
    let mut seen = vec![0u32; tris.len()];
    let mut stamp = 0u32;
    let mut out = Vec::new();
    let eps2d = 1e-9 * span_x * span_y;
    let mut frac: Vec<(f64, f64)> = Vec::new();
    let mut occ: Vec<(f64, f64)> = Vec::new();

    for &(a, da, b, db) in segs {
        let emin_x = a.x.min(b.x);
        let emin_y = a.y.min(b.y);
        let emax_x = a.x.max(b.x);
        let emax_y = a.y.max(b.y);
        let (cx0, cy0) = cell_of(emin_x, emin_y);
        let (cx1, cy1) = cell_of(emax_x, emax_y);
        stamp += 1;
        let mut candidates: Vec<usize> = Vec::new();
        for cy in cy0..=cy1 {
            for cx in cx0..=cx1 {
                for &ti in &grid[cy * ncell + cx] {
                    if seen[ti] != stamp {
                        seen[ti] = stamp;
                        let t = &tris[ti];
                        if t.max.x < emin_x - 1e-12 || t.min.x > emax_x + 1e-12 || t.max.y < emin_y - 1e-12 || t.min.y > emax_y + 1e-12 {
                            continue;
                        }
                        candidates.push(ti);
                    }
                }
            }
        }
        frac.clear();
        frac.push((0.0, 1.0));
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        for ti in candidates {
            let t = &tris[ti];
            let area = (t.p[1].x - t.p[0].x) * (t.p[2].y - t.p[0].y) - (t.p[2].x - t.p[0].x) * (t.p[1].y - t.p[0].y);
            if area.abs() < eps2d {
                continue;
            }
            let s = area.signum();
            let mut t0 = 0.0f64;
            let mut t1 = 1.0f64;
            let mut ok = true;
            for k in 0..3 {
                let q0 = t.p[k];
                let q1 = t.p[(k + 1) % 3];
                // inside: s * cross(q1-q0, x-q0) >= 0
                let ex = q1.x - q0.x;
                let ey = q1.y - q0.y;
                let c0 = s * (ex * (a.y - q0.y) - ey * (a.x - q0.x));
                let c1 = s * (ex * dy - ey * dx);
                if c1.abs() < 1e-15 {
                    if c0 < 0.0 {
                        ok = false;
                        break;
                    }
                } else {
                    let tc = -c0 / c1;
                    if c1 > 0.0 {
                        t0 = t0.max(tc);
                    } else {
                        t1 = t1.min(tc);
                    }
                    if t0 > t1 {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || t1 - t0 < 1e-12 {
                continue;
            }
            let depth_tri = |tt: f64| -> f64 {
                let x = a.x + dx * tt;
                let y = a.y + dy * tt;
                // barycentric coordinates
                let v0x = t.p[1].x - t.p[0].x;
                let v0y = t.p[1].y - t.p[0].y;
                let v1x = t.p[2].x - t.p[0].x;
                let v1y = t.p[2].y - t.p[0].y;
                let v2x = x - t.p[0].x;
                let v2y = y - t.p[0].y;
                let den = v0x * v1y - v1x * v0y;
                let b1 = (v2x * v1y - v1x * v2y) / den;
                let b2 = (v0x * v2y - v2x * v0y) / den;
                let b0 = 1.0 - b1 - b2;
                b0 * t.z[0] + b1 * t.z[1] + b2 * t.z[2]
            };
            let f0 = (da + (db - da) * t0) - depth_tri(t0) - eps_depth;
            let f1 = (da + (db - da) * t1) - depth_tri(t1) - eps_depth;
            let occl: Option<(f64, f64)> = if f0 > 0.0 && f1 > 0.0 {
                Some((t0, t1))
            } else if f0 <= 0.0 && f1 <= 0.0 {
                None
            } else {
                let tr = t0 + (0.0 - f0) * (t1 - t0) / (f1 - f0);
                if f1 > f0 {
                    Some((tr, t1))
                } else {
                    Some((t0, tr))
                }
            };
            if let Some((o0, o1)) = occl {
                if o1 - o0 < 1e-12 {
                    continue;
                }
                occ.clear();
                for &(f0, f1) in &frac {
                    if o1 <= f0 || o0 >= f1 {
                        occ.push((f0, f1));
                    } else {
                        if o0 > f0 + 1e-12 {
                            occ.push((f0, o0));
                        }
                        if o1 < f1 - 1e-12 {
                            occ.push((o1, f1));
                        }
                    }
                }
                std::mem::swap(&mut frac, &mut occ);
                if frac.is_empty() {
                    break;
                }
            }
        }
        for (t0, t1) in &frac {
            if t1 - t0 > 1e-9 {
                out.push((
                    Pt::new(a.x + dx * t0, a.y + dy * t0),
                    Pt::new(a.x + dx * t1, a.y + dy * t1),
                ));
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Chain merging, simplification, circle / arc fitting
// ---------------------------------------------------------------------------

fn key_pt(p: Pt) -> (i64, i64) {
    ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64)
}

fn merge_chains(segs: &[(Pt, Pt)]) -> Vec<Vec<Pt>> {
    let mut node_id: HashMap<(i64, i64), usize> = HashMap::new();
    let mut pts: Vec<Pt> = Vec::new();
    let mut adj: Vec<Vec<usize>> = Vec::new();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    let get_node = |p: Pt, node_id: &mut HashMap<(i64, i64), usize>, pts: &mut Vec<Pt>, adj: &mut Vec<Vec<usize>>| -> usize {
        let k = key_pt(p);
        if let Some(&id) = node_id.get(&k) {
            id
        } else {
            let id = pts.len();
            pts.push(p);
            adj.push(Vec::new());
            node_id.insert(k, id);
            id
        }
    };
    for &(a, b) in segs {
        let ia = get_node(a, &mut node_id, &mut pts, &mut adj);
        let ib = get_node(b, &mut node_id, &mut pts, &mut adj);
        if ia == ib {
            continue;
        }
        let e = edges.len();
        edges.push((ia, ib));
        adj[ia].push(e);
        adj[ib].push(e);
    }
    let mut visited = vec![false; edges.len()];
    let mut chains: Vec<Vec<Pt>> = Vec::new();
    let walk = |start_node: usize, first_edge: usize, visited: &mut Vec<bool>| -> (Vec<Pt>, bool) {
        let mut path = vec![pts[start_node]];
        let mut cur = start_node;
        let mut ei = first_edge;
        let mut closed = false;
        loop {
            if visited[ei] {
                break;
            }
            visited[ei] = true;
            let (a, b) = edges[ei];
            let nxt = if a == cur { b } else { a };
            path.push(pts[nxt]);
            cur = nxt;
            if cur == start_node {
                closed = true;
                break;
            }
            if adj[cur].len() != 2 {
                break;
            }
            let mut next_edge = None;
            for &e in &adj[cur] {
                if !visited[e] {
                    next_edge = Some(e);
                    break;
                }
            }
            match next_edge {
                Some(e) => ei = e,
                None => break,
            }
        }
        (path, closed)
    };
    // Open chains start at nodes with degree != 2.
    for n in 0..pts.len() {
        if adj[n].len() != 2 {
            for &e in &adj[n] {
                if !visited[e] {
                    let (p, _c) = walk(n, e, &mut visited);
                    chains.push(p);
                }
            }
        }
    }
    // Remaining closed loops.
    for e in 0..edges.len() {
        if !visited[e] {
            let (p, _c) = walk(edges[e].0, e, &mut visited);
            chains.push(p);
        }
    }
    chains
}

fn simplify_collinear(pts: &[Pt]) -> Vec<Pt> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let mut out = vec![pts[0]];
    for i in 1..pts.len() - 1 {
        let a = out[out.len() - 1];
        let b = pts[i];
        let c = pts[i + 1];
        let ab = b.sub(a);
        let bc = c.sub(b);
        let cross = ab.x * bc.y - ab.y * bc.x;
        let scale = ab.len() * bc.len();
        if scale > 1e-12 && cross.abs() / scale < 1e-7 && ab.dot(bc) >= 0.0 {
            continue;
        }
        out.push(b);
    }
    out.push(pts[pts.len() - 1]);
    out
}

/// A chain can only be a circle/arc if it has no sharp corners (max turn <= 25 deg).
fn is_round_path(pts: &[Pt], closed: bool) -> bool {
    let n = pts.len();
    if n < 4 {
        return false;
    }
    let start = if closed { 0 } else { 1 };
    let end = if closed { n } else { n - 1 };
    let mut max_turn = 0.0f64;
    for i in start..end {
        let prev = pts[(i + n - 1) % n];
        let cur = pts[i];
        let next = pts[(i + 1) % n];
        let a = cur.sub(prev);
        let b = next.sub(cur);
        let la = a.len();
        let lb = b.len();
        if la < 1e-12 || lb < 1e-12 {
            continue;
        }
        let c = (a.dot(b) / (la * lb)).clamp(-1.0, 1.0);
        let turn = c.acos().to_degrees();
        if turn > max_turn {
            max_turn = turn;
        }
    }
    max_turn <= 25.0
}

/// Least-squares circle fit; returns center and radius if all points lie on it.
pub fn fit_circle(pts: &[Pt]) -> Option<(Pt, f64)> {
    let n = pts.len();
    if n < 4 {
        return None;
    }
    let mut mx = 0.0;
    let mut my = 0.0;
    for p in pts {
        mx += p.x;
        my += p.y;
    }
    mx /= n as f64;
    my /= n as f64;
    let mut suu = 0.0;
    let mut suv = 0.0;
    let mut svv = 0.0;
    let mut bu = 0.0;
    let mut bv = 0.0;
    for p in pts {
        let u = p.x - mx;
        let v = p.y - my;
        let w = u * u + v * v;
        suu += u * u;
        suv += u * v;
        svv += v * v;
        bu += 0.5 * w * u;
        bv += 0.5 * w * v;
    }
    let det = suu * svv - suv * suv;
    if det.abs() < 1e-12 {
        return None;
    }
    let uc = (bu * svv - bv * suv) / det;
    let vc = (suu * bv - suv * bu) / det;
    let c = Pt::new(mx + uc, my + vc);
    // Radius as mean distance is more robust than the algebraic estimate.
    let r = pts.iter().map(|p| p.sub(c).len()).sum::<f64>() / n as f64;
    if r < 1e-3 {
        return None;
    }
    let mut max_err = 0.0f64;
    for p in pts {
        max_err = max_err.max((p.sub(c).len() - r).abs());
    }
    if max_err > (0.005_f64).max(r * 0.002) {
        return None;
    }
    // Reject nearly collinear point sets (fit through a line).
    if svv < 1e-9 || det < 1e-6 * suu * svv {
        return None;
    }
    Some((c, r))
}
#[cfg(test)]
mod tests {
    use super::*;
    use chigui_core::Drawing;

    fn cube_mesh() -> Mesh {
        // 100 x 40 x 60 mm box, Z-up, millimetres; corner at origin.
        let mut verts = Vec::new();
        for &x in &[0.0, 100.0] {
            for &y in &[0.0, 40.0] {
                for &z in &[0.0, 60.0] {
                    verts.push([x, y, z]);
                }
            }
        }
        // index = ix*4 + iy*2 + iz
        let idx = |ix: usize, iy: usize, iz: usize| ix * 4 + iy * 2 + iz;
        let mut tris = Vec::new();
        // x faces
        for &ix in &[0usize, 1] {
            tris.push([idx(ix, 0, 0), idx(ix, 1, 0), idx(ix, 1, 1)]);
            tris.push([idx(ix, 0, 0), idx(ix, 1, 1), idx(ix, 0, 1)]);
        }
        // y faces
        for &iy in &[0usize, 1] {
            tris.push([idx(0, iy, 0), idx(1, iy, 0), idx(1, iy, 1)]);
            tris.push([idx(0, iy, 0), idx(1, iy, 1), idx(0, iy, 1)]);
        }
        // z faces
        for &iz in &[0usize, 1] {
            tris.push([idx(0, 0, iz), idx(1, 0, iz), idx(1, 1, iz)]);
            tris.push([idx(0, 0, iz), idx(1, 1, iz), idx(0, 1, iz)]);
        }
        Mesh { name: "box".into(), verts, tris }
    }

    fn projected_bbox(view: ViewKind) -> (f64, f64) {
        let ents = project_meshes(&[cube_mesh()], &ProjectOptions::new(view));
        assert!(!ents.is_empty(), "projection must yield entities");
        let mut d = Drawing::new(chigui_core::Unit::Mm);
        for e in ents {
            d.add_item(None, e).unwrap();
        }
        let bb = d.bbox();
        (bb.width(), bb.height())
    }

    #[test]
    fn orthographic_projection_box_extents() {
        // Front = X-Z, Top = X-Y, Right = Y-Z (Sculta blueprint convention).
        let (fw, fh) = projected_bbox(ViewKind::Front);
        assert!((fw - 100.0).abs() < 1e-6 && (fh - 60.0).abs() < 1e-6, "front {fw}x{fh}");
        let (tw, th) = projected_bbox(ViewKind::Top);
        assert!((tw - 100.0).abs() < 1e-6 && (th - 40.0).abs() < 1e-6, "top {tw}x{th}");
        let (rw, rh) = projected_bbox(ViewKind::Right);
        assert!((rw - 40.0).abs() < 1e-6 && (rh - 60.0).abs() < 1e-6, "right {rw}x{rh}");
    }

    #[test]
    fn top_view_depth_is_smaller_for_higher_z() {
        // Top view looks down from +Z: a point with larger Z is nearer the viewer,
        // so its depth must be smaller (HLR hides larger depth).
        let (_, z_low) = ViewKind::Top.uvz([1.0, 2.0, 0.0]);
        let (_, z_high) = ViewKind::Top.uvz([1.0, 2.0, 17.0]);
        assert!(z_high < z_low, "Top depth must decrease with height: {z_high} vs {z_low}");
        let (_, b_low) = ViewKind::Bottom.uvz([1.0, 2.0, 0.0]);
        let (_, b_high) = ViewKind::Bottom.uvz([1.0, 2.0, 17.0]);
        assert!(b_high > b_low, "Bottom depth must increase with height: {b_high} vs {b_low}");
        let (_, f_near) = ViewKind::Front.uvz([0.0, -10.0, 0.0]);
        let (_, f_far) = ViewKind::Front.uvz([0.0, 10.0, 0.0]);
        assert!(f_near < f_far, "Front keeps +Y as farther depth");
    }

    #[test]
    fn rectangle_outline_is_not_fitted_as_circle() {
        // The four corners of a rectangle are concyclic - fitting a circle would be wrong.
        let rect = vec![
            Pt::new(0.0, 0.0),
            Pt::new(100.0, 0.0),
            Pt::new(100.0, 50.0),
            Pt::new(0.0, 50.0),
        ];
        assert!(!is_round_path(&rect, true));
        let ents = project_meshes(&[cube_mesh()], &ProjectOptions::new(ViewKind::Front));
        assert!(
            ents.iter().all(|e| !matches!(e.geom, chigui_core::Geom::Circle { .. })),
            "box faces must not be turned into circles"
        );
    }

    #[test]
    fn circle_fit_recognises_sampled_circle() {
        let mut pts = Vec::new();
        for i in 0..36 {
            let a = (i as f64) * 10.0_f64.to_radians();
            pts.push(Pt::new(10.0 + 50.0 * a.cos(), -5.0 + 50.0 * a.sin()));
        }
        assert!(is_round_path(&pts, true));
        let (c, r) = fit_circle(&pts).expect("circle should fit");
        assert!((c.x - 10.0).abs() < 1e-6 && (c.y + 5.0).abs() < 1e-6);
        assert!((r - 50.0).abs() < 1e-6);
    }

    #[test]
    fn obj_and_stl_readers_parse_and_scale() {
        // OBJ in metres? read_obj treats units as-is (mm), simple triangle.
        let obj = "v 0 0 0\nv 10 0 0\nv 0 10 0\nf 1 2 3\n";
        let ms = super::super::mesh::read_obj(obj).expect("obj parse");
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].tris.len(), 1);
        // Binary STL: one triangle with mm coordinates.
        let mut stl = Vec::new();
        stl.extend_from_slice(&[0u8; 80]);
        stl.extend_from_slice(&1u32.to_le_bytes());
        for _ in 0..3 {
            stl.extend_from_slice(&0.0f32.to_le_bytes());
        }
        let v: [[f32; 3]; 3] = [[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [0.0, 30.0, 0.0]];
        for p in v {
            for c in p {
                stl.extend_from_slice(&c.to_le_bytes());
            }
        }
        stl.extend_from_slice(&0u16.to_le_bytes());
        let ms = super::super::mesh::read_stl(&stl).expect("stl parse");
        assert_eq!(ms.len(), 1);
        assert_eq!(ms[0].tris.len(), 1);
        assert!((ms[0].verts[1][0] - 20.0).abs() < 1e-5);
    }
}
