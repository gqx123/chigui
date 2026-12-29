//! Dimension geometry generation shared by SVG, DXF (baked + native) and validation.

use crate::entity::{DimKind, LinearDim, RadialDim, RadialKind};
use crate::geom::{fmt_dim, Pt};
use crate::style::DimStyle;
use crate::units::Unit;

#[derive(Clone, Debug)]
pub struct DimGraphics {
    pub measured: f64,
    pub text: String,
    pub lines: Vec<(Pt, Pt)>,
    /// Filled arrow triangles (three points, tip first).
    pub arrows: Vec<[Pt; 3]>,
    pub text_pos: Pt,
    pub text_rot: f64,
    pub text_h: f64,
}

fn unit_dir(a: Pt, b: Pt) -> Option<(Pt, Pt)> {
    let d = b.sub(a);
    let l = d.len();
    if l < 1e-12 {
        None
    } else {
        let u = Pt::new(d.x / l, d.y / l);
        Some((u, Pt::new(-u.y, u.x)))
    }
}

fn arrow(tip: Pt, inward: Pt, size: f64) -> [Pt; 3] {
    let hw = size * 0.18;
    let n = Pt::new(-inward.y, inward.x);
    let base = tip.add(inward.mul(size));
    [tip, base.add(n.mul(hw)), base.sub(n.mul(hw))]
}

fn readable_angle(deg: f64) -> f64 {
    let mut a = deg % 360.0;
    if a > 180.0 {
        a -= 360.0;
    }
    if a > 90.0 + 1e-9 {
        a -= 180.0;
    }
    if a < -90.0 - 1e-9 {
        a += 180.0;
    }
    a
}

pub fn linear_measured(dm: &LinearDim) -> f64 {
    let dx = dm.b.x - dm.a.x;
    let dy = dm.b.y - dm.a.y;
    match dm.kind {
        DimKind::Horizontal => dx.abs(),
        DimKind::Vertical => dy.abs(),
        DimKind::Aligned => (dx * dx + dy * dy).sqrt(),
        DimKind::Rotated(theta) => {
            let r = theta.to_radians();
            (dx * r.cos() + dy * r.sin()).abs()
        }
    }
}

pub fn linear_graphics(dm: &LinearDim, st: &DimStyle, unit: Unit) -> DimGraphics {
    let raw = linear_measured(dm);
    let text = match &dm.text {
        Some(t) => t.clone(),
        None => format!("{}{}{}", st.prefix, fmt_dim(raw / unit.factor_mm(), st.decimals), st.suffix),
    };
    let ah = st.arrow_size;
    let mut g = DimGraphics {
        measured: raw,
        text,
        lines: Vec::new(),
        arrows: Vec::new(),
        text_pos: Pt::new(0.0, 0.0),
        text_rot: 0.0,
        text_h: st.text_h,
    };
    let a = dm.a;
    let b = dm.b;
    let mid = Pt::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
    let (dir, normal) = match dm.kind {
        DimKind::Horizontal => (Pt::new(1.0, 0.0), Pt::new(0.0, 1.0)),
        DimKind::Vertical => (Pt::new(0.0, 1.0), Pt::new(1.0, 0.0)),
        DimKind::Aligned => match unit_dir(a, b) {
            Some((d, n)) => (d, n),
            None => (Pt::new(1.0, 0.0), Pt::new(0.0, 1.0)),
        },
        DimKind::Rotated(theta) => {
            let r = theta.to_radians();
            let d = Pt::new(r.cos(), r.sin());
            (d, Pt::new(-d.y, d.x))
        }
    };
    // Points on the dimension line.
    let (p1, p2) = match dm.kind {
        DimKind::Horizontal => {
            let y = mid.y + dm.offset;
            (Pt::new(a.x, y), Pt::new(b.x, y))
        }
        DimKind::Vertical => {
            let x = mid.x + dm.offset;
            (Pt::new(x, a.y), Pt::new(x, b.y))
        }
        _ => (a.add(normal.mul(dm.offset)), b.add(normal.mul(dm.offset))),
    };
    // Extension lines.
    for (base, p) in [(a, p1), (b, p2)] {
        if let Some((u, _)) = unit_dir(base, p) {
            let start = base.add(u.mul(st.ext_offset));
            let end = p.add(u.mul(st.ext_overshoot));
            g.lines.push((start, end));
        }
    }
    // Dimension line.
    g.lines.push((p1, p2));
    // Arrows.
    if let Some((u, _)) = unit_dir(p1, p2) {
        g.arrows.push(arrow(p1, u, ah));
        g.arrows.push(arrow(p2, u.mul(-1.0), ah));
    }
    // Text follows mechanical-drawing convention (GB/T 4458.4): it sits ON the
    // dimension line (not on the far side) — above a horizontal line, and to the
    // left of a vertical line with the text rotated 90° (head pointing left),
    // centered along the line and separated from it by text_gap.
    let rot = match dm.kind {
        DimKind::Horizontal => 0.0,
        DimKind::Vertical => 90.0,
        _ => readable_angle(dir.y.atan2(dir.x).to_degrees()),
    };
    let rr = rot.to_radians();
    let up = Pt::new(-rr.sin(), rr.cos());
    let tmid = Pt::new((p1.x + p2.x) * 0.5, (p1.y + p2.y) * 0.5);
    g.text_pos = tmid.add(up.mul(st.text_gap + st.text_h * 0.5));
    g.text_rot = rot;
    g
}

pub fn radial_measured(rd: &RadialDim) -> f64 {
    match rd.kind {
        RadialKind::Radius => rd.r,
        RadialKind::Diameter => 2.0 * rd.r,
    }
}

/// Rough text width estimate shared by layout, bounding boxes and callout shoulders.
pub fn est_text_w(text: &str, text_h: f64) -> f64 {
    text.chars().count() as f64 * text_h * 0.62
}

/// Radial direction (from the circle centre toward the arrow point on the circle).
/// When a callout elbow is given, the leader direction is `centre -> elbow`.
/// Axis-aligned directions (horizontal/vertical, ±10°) are avoided for circles and
/// snapped to the adjacent 45° diagonal.
pub fn radial_dir(rd: &RadialDim) -> Pt {
    let deg = if let Some(elbow) = rd.leader {
        let v = elbow.sub(rd.center);
        if v.len() > 1e-9 {
            v.y.atan2(v.x).to_degrees()
        } else {
            rd.angle
        }
    } else {
        rd.angle
    };
    let a = safe_radial_angle(deg).to_radians();
    Pt::new(a.cos(), a.sin())
}

/// Keep circle dimensions off the horizontal/vertical axes: directions within 10°
/// of a multiple of 90° are rotated onto the adjacent 45° diagonal.
fn safe_radial_angle(deg: f64) -> f64 {
    let a = deg.rem_euclid(360.0);
    let k = (a / 90.0).round();
    let off = a - k * 90.0;
    if off.abs() < 10.0 {
        k * 90.0 + if off >= 0.0 { 45.0 } else { -45.0 }
    } else {
        a
    }
}

/// Append the horizontal landing line (shoulder) and the text sitting just above it.
fn push_shoulder(g: &mut DimGraphics, center: Pt, elbow: Pt, th: f64, tw: f64, gap: f64) {
    let pad = (th * 0.45).max(gap);
    // Shoulder continues away from the circle centre horizontally.
    let side = if elbow.x >= center.x { 1.0 } else { -1.0 };
    let sh_end = Pt::new(elbow.x + side * (tw + 2.0 * pad), elbow.y);
    g.lines.push((elbow, sh_end));
    // Text bottom edge sits `gap` above the shoulder line (GB/T 4458.4: 注写在
    // 横线上方 / 尺寸线上方), text box centered along the shoulder.
    g.text_pos = Pt::new(elbow.x + side * (tw * 0.5 + pad), elbow.y + th * 0.5 + gap);
    g.text_rot = 0.0;
}

/// Radius callout: one arrow touching the arc, radial leader to the elbow in blank
/// space, then the horizontal shoulder carrying the text.
fn push_radius_callout(
    g: &mut DimGraphics,
    center: Pt,
    q: Pt,
    dir: Pt,
    elbow: Pt,
    th: f64,
    tw: f64,
    ah: f64,
    gap: f64,
) {
    g.lines.push((q, elbow));
    g.arrows.push(arrow(q, dir, ah));
    push_shoulder(g, center, elbow, th, tw, gap);
}

/// Extra dimension-line tail beyond the far side of the circle (mechanical drawing
/// diameter style: the line passes through the centre and overshoots the far
/// circumference a little before ending).
pub fn diameter_tail(r: f64, arrow: f64) -> f64 {
    (r * 0.5).max(arrow * 1.5)
}

/// Diameter callout following the mechanical-drawing style the user asked for:
/// - the dimension line passes through the centre and is never horizontal/vertical
///   when placed automatically;
/// - two arrowheads sit OUTSIDE the circle, one on each end of the diameter, with
///   their tips on the circumference pointing INWARD toward the centre;
/// - the line overshoots both arrow bases a little (tail on the far side);
/// - from the near arrow it continues radially out to the elbow in blank space,
///   turns into a horizontal shoulder, and the text sits on the shoulder line.
fn push_diameter_callout(
    g: &mut DimGraphics,
    center: Pt,
    dir: Pt,
    r: f64,
    elbow: Pt,
    th: f64,
    tw: f64,
    ah: f64,
    gap: f64,
) {
    let q = center.add(dir.mul(r));
    let q2 = center.sub(dir.mul(r));
    let tail = diameter_tail(r, ah);
    let tail_end = q2.sub(dir.mul(tail));
    g.lines.push((tail_end, elbow));
    // Outside arrowheads pointing inward: tip on the circumference, base outside.
    g.arrows.push(arrow(q, dir, ah));
    g.arrows.push(arrow(q2, dir.mul(-1.0), ah));
    push_shoulder(g, center, elbow, th, tw, gap);
}

/// Outer distance from the circle edge to an automatic elbow when no explicit
/// `elbow=` is given: far enough that the landing line and text clear the circle
/// (≈ 1.15 r beyond the rim, matching the reference CAD diameter style).
pub fn auto_callout_lead(r: f64, th: f64) -> f64 {
    (r * 1.15).max(th * 2.0)
}

pub fn radial_graphics(rd: &RadialDim, st: &DimStyle, unit: Unit) -> DimGraphics {
    let raw = radial_measured(rd);
    let text = match &rd.text {
        Some(t) => t.clone(),
        None => {
            let prefix = match rd.kind {
                RadialKind::Radius => "R",
                RadialKind::Diameter => "Φ",
            };
            format!(
                "{}{}{}{}",
                st.prefix,
                prefix,
                fmt_dim(raw / unit.factor_mm(), st.decimals),
                st.suffix
            )
        }
    };
    let dir = radial_dir(rd);
    let ah = st.arrow_size;
    let th = st.text_h;
    let tw = est_text_w(&text, th);
    let mut g = DimGraphics {
        measured: raw,
        text,
        lines: Vec::new(),
        arrows: Vec::new(),
        text_pos: Pt::new(0.0, 0.0),
        text_rot: 0.0,
        text_h: th,
    };
    // Mechanical drawing standard: every diameter / radius dimension is a callout
    // outside the circle. An explicit elbow= controls where; otherwise an elbow is
    // placed radially outside the circle along the axis-avoiding `angle`.
    // The elbow must clear the outside arrowheads so the line can reach the shoulder.
    let min_dist = rd.r + auto_callout_lead(rd.r, th).max(ah * 1.6);
    let elbow = match rd.leader {
        Some(e) => {
            let d = e.sub(rd.center).len();
            if d >= rd.r + ah * 1.6 {
                // Keep the explicit elbow's distance but along the sanitised direction.
                rd.center.add(dir.mul(d))
            } else {
                rd.center.add(dir.mul(min_dist))
            }
        }
        None => rd.center.add(dir.mul(min_dist)),
    };
    match rd.kind {
        RadialKind::Diameter => {
            push_diameter_callout(&mut g, rd.center, dir, rd.r, elbow, th, tw, ah, st.text_gap);
        }
        RadialKind::Radius => {
            let q = rd.center.add(dir.mul(rd.r));
            push_radius_callout(&mut g, rd.center, q, dir, elbow, th, tw, ah, st.text_gap);
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dia(center: Pt, r: f64, text: &str, leader: Option<Pt>) -> RadialDim {
        RadialDim {
            center,
            r,
            angle: 45.0,
            kind: RadialKind::Diameter,
            text: Some(text.into()),
            expect: None,
            leader,
        }
    }

    #[test]
    fn diameter_callout_has_outside_inward_arrows_tail_and_shoulder() {
        // Mechanical drawing style: dimension line through the centre, two arrows
        // OUTSIDE the circle pointing inward (tips on the circumference), a tail
        // overshooting the far rim, radial run-out to the elbow, horizontal shoulder
        // and the text above the shoulder line. The elbow is oblique (never H/V).
        let st = DimStyle::standard();
        let c = Pt::new(15.0, 15.0);
        let r = 4.0;
        let elbow = Pt::new(-22.0, -7.0);
        let rd = dia(c, r, "4×Φ8", Some(elbow));
        let g = radial_graphics(&rd, &st, Unit::Mm);
        assert_eq!(g.lines.len(), 2, "dimension line + shoulder");
        let (a, b) = g.lines[0];
        assert!((b.x - elbow.x).abs() < 1e-9 && (b.y - elbow.y).abs() < 1e-9, "line ends at elbow: {b:?}");
        // The line passes through the circle centre.
        let u = b.sub(a);
        let w = c.sub(a);
        assert!((u.x * w.y - u.y * w.x).abs() / u.len() < 1e-9, "passes through centre");
        // `a` is the tail end beyond the far rim (opposite side from the elbow).
        let da = a.sub(c);
        assert!(da.len() > r + st.arrow_size, "tail overshoots the far rim past the arrow base");
        assert!(da.x * (b.x - c.x) + da.y * (b.y - c.y) < 0.0, "tail is on the opposite side");
        // Two arrowheads outside the circle: tips on the circumference, bases farther out.
        assert_eq!(g.arrows.len(), 2, "one outside arrowhead at each end of the diameter");
        let tips: Vec<Pt> = g.arrows.iter().map(|ar| ar[0]).collect();
        for t in &tips {
            assert!((t.sub(c).len() - r).abs() < 1e-9, "arrow tip on circumference");
        }
        let d0 = tips[0].sub(c);
        let d1 = tips[1].sub(c);
        assert!((d0.x * d1.x + d0.y * d1.y + r * r).abs() < 1e-9, "arrows at opposite ends");
        for ar in &g.arrows {
            let base = Pt::new((ar[1].x + ar[2].x) * 0.5, (ar[1].y + ar[2].y) * 0.5);
            let base_out = base.sub(c);
            assert!(base_out.len() > r + 1e-9, "arrowhead base sits OUTSIDE the circle: {base:?}");
            let tip = ar[0];
            assert!(
                (base.x - tip.x) * (tip.x - c.x) + (base.y - tip.y) * (tip.y - c.y) > 0.0,
                "arrow points from outside toward the centre"
            );
        }
        let (s0, s1) = g.lines[1];
        assert!((s0.y - s1.y).abs() < 1e-9, "shoulder is horizontal");
        assert!(s1.x < s0.x, "shoulder extends left, away from the circle");
        assert!(g.text_pos.x < elbow.x && g.text_pos.y > elbow.y, "text sits above shoulder outside");
        assert!((g.text_pos.y - (elbow.y + st.text_h * 0.5 + st.text_gap)).abs() < 1e-9);
        assert_eq!(g.measured, 8.0);
    }

    #[test]
    fn circle_dimensions_avoid_horizontal_and_vertical_lines() {
        let st = DimStyle::standard();
        // Auto diameter: axis-aligned angles (and 45°) must never yield H/V lines.
        for angle in [0.0, 90.0, 180.0, 270.0, 45.0] {
            let mut rd = dia(Pt::new(60.0, 35.0), 15.0, "Φ30", None);
            rd.angle = angle;
            let g = radial_graphics(&rd, &st, Unit::Mm);
            assert_eq!(g.lines.len(), 2, "diameter line + shoulder");
            assert_eq!(g.arrows.len(), 2, "two outside arrows");
            let (a, b) = g.lines[0];
            let u = b.sub(a);
            let line_deg = u.y.atan2(u.x).to_degrees().rem_euclid(90.0);
            assert!(line_deg > 15.0 && line_deg < 75.0, "angle {angle} -> line {line_deg} is axis-aligned");
            // Still through the centre; both arrow bases outside the circle.
            let w = Pt::new(60.0, 35.0).sub(a);
            assert!((u.x * w.y - u.y * w.x).abs() / u.len() < 1e-9);
            for ar in &g.arrows {
                let base = Pt::new((ar[1].x + ar[2].x) * 0.5, (ar[1].y + ar[2].y) * 0.5);
                assert!(base.sub(Pt::new(60.0, 35.0)).len() > 15.0);
            }
            let c = Pt::new(60.0, 35.0);
            let (s0, s1) = g.lines[1];
            assert!((s0.y - s1.y).abs() < 1e-9, "shoulder is horizontal");
            assert!(
                (s1.x - s0.x) * (b.x - c.x) > 0.0,
                "shoulder extends outward away from the circle centre"
            );
            assert!(g.text_pos.y > s0.y, "text above shoulder");
            assert_eq!(g.measured, 30.0);
        }
        // Explicit horizontal elbow (100, 0) is rotated to the 45° diagonal at the same distance.
        let rd = dia(Pt::new(0.0, 0.0), 20.0, "Φ40", Some(Pt::new(100.0, 0.0)));
        let g = radial_graphics(&rd, &st, Unit::Mm);
        let (_, elbow) = g.lines[0];
        let deg = elbow.y.atan2(elbow.x).to_degrees();
        assert!((deg - 45.0).abs() < 1e-9, "explicit H/V elbow is rotated off-axis: {deg}");
        assert!((elbow.sub(Pt::new(0.0, 0.0)).len() - 100.0).abs() < 1e-9, "distance kept");
        // Radius auto leader is also kept off the axes.
        let mut rr = dia(Pt::new(0.0, 0.0), 10.0, "R10", None);
        rr.kind = RadialKind::Radius;
        rr.angle = 90.0;
        let g = radial_graphics(&rr, &st, Unit::Mm);
        assert_eq!(g.arrows.len(), 1);
        let (q, b) = g.lines[0];
        let leader_deg = (b.y - q.y).atan2(b.x - q.x).to_degrees().rem_euclid(90.0);
        assert!(leader_deg > 15.0 && leader_deg < 75.0, "radius leader is slanted: {leader_deg}");
    }

    #[test]
    fn small_hole_without_elbow_still_gets_full_diameter_callout() {
        let st = DimStyle::standard();
        let rd = dia(Pt::new(0.0, 0.0), 4.0, "4×Φ8", None);
        let g = radial_graphics(&rd, &st, Unit::Mm);
        assert_eq!(g.lines.len(), 2);
        assert_eq!(g.arrows.len(), 2, "diameter style keeps two arrows");
        for ar in &g.arrows {
            let base = Pt::new((ar[1].x + ar[2].x) * 0.5, (ar[1].y + ar[2].y) * 0.5);
            assert!(base.len() > 4.0, "auto diameter also uses outside arrowheads");
        }
        assert!(g.text_pos.x > 4.0, "text is pushed outside the hole");
    }

    #[test]
    fn elbow_inside_circle_is_pushed_back_outside() {
        let st = DimStyle::standard();
        let rd = dia(Pt::new(0.0, 0.0), 20.0, "Φ40", Some(Pt::new(5.0, 0.0)));
        let g = radial_graphics(&rd, &st, Unit::Mm);
        assert_eq!(g.lines.len(), 2);
        assert_eq!(g.arrows.len(), 2);
        let (_, elbow) = g.lines[0];
        let d = elbow.sub(Pt::new(0.0, 0.0)).len();
        assert!(d > 20.0 + st.arrow_size * 1.6, "elbow clears the circle and arrow base: {elbow:?}");
        let deg = elbow.y.atan2(elbow.x).to_degrees().rem_euclid(90.0);
        assert!(deg > 15.0 && deg < 75.0, "pushed elbow stays off the axes: {deg}");
    }

    #[test]
    fn linear_text_sits_on_dimension_line_like_mechanical_drawing() {
        let st = DimStyle::standard();
        // Horizontal, dimension line below the part (offset = -14):
        // text must be ABOVE the line, upright, centered.
        let mut dm = LinearDim {
            a: Pt::new(0.0, 0.0),
            b: Pt::new(120.0, 0.0),
            offset: -14.0,
            kind: DimKind::Horizontal,
            text: None,
            expect: None,
        };
        let g = linear_graphics(&dm, &st, Unit::Mm);
        assert_eq!(g.text, "120");
        assert_eq!(g.text_rot, 0.0);
        let line_y = -14.0;
        assert!((g.text_pos.x - 60.0).abs() < 1e-9);
        assert!((g.text_pos.y - (line_y + st.text_gap + st.text_h * 0.5)).abs() < 1e-9);
        assert!(g.text_pos.y > line_y, "horizontal text above dimension line");

        // Vertical, dimension line left of the part: text rotated 90° (head left),
        // immediately left of the line; point order must not flip it.
        dm.a = Pt::new(0.0, 70.0);
        dm.b = Pt::new(0.0, 0.0);
        dm.offset = -14.0;
        dm.kind = DimKind::Vertical;
        let g = linear_graphics(&dm, &st, Unit::Mm);
        assert_eq!(g.text_rot, 90.0);
        let line_x = -14.0;
        assert!((g.text_pos.y - 35.0).abs() < 1e-9);
        assert!((g.text_pos.x - (line_x - st.text_gap - st.text_h * 0.5)).abs() < 1e-9);
        assert!(g.text_pos.x < line_x, "vertical text left of dimension line");

        // Horizontal dimension line above the part (offset > 0) still reads above the line.
        dm.a = Pt::new(0.0, 0.0);
        dm.b = Pt::new(120.0, 0.0);
        dm.offset = 14.0;
        dm.kind = DimKind::Horizontal;
        let g = linear_graphics(&dm, &st, Unit::Mm);
        assert!((g.text_pos.y - (14.0 + st.text_gap + st.text_h * 0.5)).abs() < 1e-9);
        assert!(g.text_pos.y > 14.0);
    }
}