//! Hatch pattern line generation (even-odd rule, supports holes).

use crate::geom::Pt;

/// Returns hatch line segments in millimetres for a non-solid hatch.
/// `ANSI31` = 45° parallel lines; `ANSI37` = cross-hatch; any other name falls back to 45°.
pub fn hatch_lines(
    loops: &[Vec<Pt>],
    pattern: &str,
    scale: f64,
    angle_deg: f64,
) -> Vec<(Pt, Pt)> {
    let name = pattern.trim().to_ascii_uppercase();
    let base_angle = match name.as_str() {
        "ANSI37" | "CROSS" => 0.0,
        _ => 45.0,
    };
    let spacing = 3.0 * scale.max(1e-3);
    let mut out = Vec::new();
    if name == "ANSI37" || name == "CROSS" {
        out.extend(single_family(loops, base_angle + angle_deg, spacing));
        out.extend(single_family(loops, base_angle + angle_deg + 90.0, spacing));
    } else {
        out.extend(single_family(loops, base_angle + angle_deg, spacing));
    }
    out
}

fn single_family(loops: &[Vec<Pt>], angle_deg: f64, spacing: f64) -> Vec<(Pt, Pt)> {
    let a = angle_deg.to_radians();
    let d = Pt::new(a.cos(), a.sin());
    let n = Pt::new(-d.y, d.x);
    let mut smin = f64::INFINITY;
    let mut smax = f64::NEG_INFINITY;
    let mut tmin = f64::INFINITY;
    let mut tmax = f64::NEG_INFINITY;
    for p in loops.iter().flatten() {
        let s = p.dot(n);
        let t = p.dot(d);
        smin = smin.min(s);
        smax = smax.max(s);
        tmin = tmin.min(t);
        tmax = tmax.max(t);
    }
    if !smin.is_finite() || !tmin.is_finite() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let k0 = (smin / spacing).ceil() as i64;
    let k1 = (smax / spacing).floor() as i64;
    let max_lines = 20_000i64;
    if k1 - k0 > max_lines {
        return out;
    }
    for k in k0..=k1 {
        let s = k as f64 * spacing;
        let mut ts: Vec<f64> = Vec::new();
        for lp in loops {
            if lp.len() < 3 {
                continue;
            }
            for i in 0..lp.len() {
                let p = lp[i];
                let q = lp[(i + 1) % lp.len()];
                edge_cross_t(p, q, n, d, s, &mut ts);
            }
        }
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mut i = 0;
        while i + 1 < ts.len() {
            let t0 = ts[i];
            let t1 = ts[i + 1];
            if t1 - t0 > 1e-9 {
                let base = n.mul(s);
                out.push((base.add(d.mul(t0)), base.add(d.mul(t1))));
            }
            i += 2;
        }
    }
    let _ = (tmin, tmax);
    out
}

/// Intersect segment p->q with line {x : x·n = s}; if crossing, push t = x·d.
fn edge_cross_t(p: Pt, q: Pt, n: Pt, d: Pt, s: f64, ts: &mut Vec<f64>) {
    let fp = p.dot(n) - s;
    let fq = q.dot(n) - s;
    if (fp > 0.0 && fq > 0.0) || (fp < 0.0 && fq < 0.0) || (fp - fq).abs() < 1e-15 {
        return;
    }
    let u = fp / (fp - fq);
    if !(-1e-12..=1.0 + 1e-12).contains(&u) {
        return;
    }
    let x = Pt::new(p.x + (q.x - p.x) * u, p.y + (q.y - p.y) * u);
    ts.push(x.dot(d));
}