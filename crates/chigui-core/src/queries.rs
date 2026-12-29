//! Geometric queries used by assertions and observations.

use crate::entity::{DimKind, Geom, Hatch, LinearDim};
use crate::dim::{linear_measured, radial_measured};

pub fn poly_signed_area(pts: &[crate::geom::Pt]) -> f64 {
    if pts.len() < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        s += a.x * b.y - b.x * a.y;
    }
    s * 0.5
}

pub fn poly_area(pts: &[crate::geom::Pt]) -> f64 {
    poly_signed_area(pts).abs()
}

pub fn geom_length(g: &Geom) -> f64 {
    match g {
        Geom::Line { a, b } => a.dist(*b),
        Geom::Polyline { pts, closed } => {
            let mut l = 0.0;
            for w in pts.windows(2) {
                l += w[0].dist(w[1]);
            }
            if *closed && pts.len() > 2 {
                l += pts[pts.len() - 1].dist(pts[0]);
            }
            l
        }
        Geom::Rect { w, h, .. } => 2.0 * (w.abs() + h.abs()),
        Geom::Circle { r, .. } => 2.0 * std::f64::consts::PI * r,
        Geom::Arc { r, start, end, .. } => {
            let mut sweep = end - start;
            while sweep <= 0.0 {
                sweep += 360.0;
            }
            while sweep > 360.0 {
                sweep -= 360.0;
            }
            r * sweep.to_radians()
        }
        Geom::Hatch(h) => h.loops.iter().map(|l| geom_length(&Geom::Polyline { pts: l.clone(), closed: true })).sum(),
        Geom::Leader { pts, .. } => pts.windows(2).map(|w| w[0].dist(w[1])).sum(),
        _ => 0.0,
    }
}

pub fn hatch_area(h: &Hatch) -> f64 {
    let mut areas: Vec<f64> = h.loops.iter().map(|l| poly_area(l)).collect();
    areas.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
    match areas.split_first() {
        Some((outer, rest)) => (outer - rest.iter().sum::<f64>()).max(0.0),
        None => 0.0,
    }
}

/// Area in square millimetres, if the geometry encloses a region.
pub fn geom_area(g: &Geom) -> Option<f64> {
    match g {
        Geom::Polyline { pts, closed } if *closed => Some(poly_area(pts)),
        Geom::Rect { w, h, .. } => Some((w * h).abs()),
        Geom::Circle { r, .. } => Some(std::f64::consts::PI * r * r),
        Geom::Solid { pts } => Some(poly_area(pts)),
        Geom::Hatch(h) => Some(hatch_area(h)),
        Geom::Point { .. } | Geom::Line { .. } | Geom::Arc { .. } | Geom::Text { .. } => None,
        Geom::Leader { .. } | Geom::Insert { .. } | Geom::LinearDim(_) | Geom::RadialDim(_) => None,
        Geom::Polyline { .. } => None,
    }
}

/// Nominal (declared) dimension value in model units.
pub fn linear_dim_measured(dm: &LinearDim) -> f64 {
    linear_measured(dm)
}

pub fn linear_dim_kind_name(k: &DimKind) -> &'static str {
    match k {
        DimKind::Horizontal => "horizontal",
        DimKind::Vertical => "vertical",
        DimKind::Aligned => "aligned",
        DimKind::Rotated(_) => "rotated",
    }
}

pub fn radial_dim_measured(rd: &crate::entity::RadialDim) -> f64 {
    radial_measured(rd)
}