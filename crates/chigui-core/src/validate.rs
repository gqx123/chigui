//! Strict invariant checks. Any diagnostic causes the evaluator to roll back.

use crate::dim::{linear_measured, radial_measured};
use crate::doc::{Diag, Drawing};
use crate::entity::{Entity, Geom};
use crate::geom::Pt;

fn finite(p: Pt) -> bool {
    p.finite()
}

fn check_pt(d: &mut Vec<Diag>, p: Pt, what: &str) {
    if !finite(p) {
        d.push(Diag::new("non_finite", format!("{what} has a non-finite coordinate")));
    }
}

pub fn validate_entity(d: &Drawing, e: &Entity) -> Vec<Diag> {
    let mut diags = Vec::new();
    if !d.layers.contains_key(&e.layer) {
        diags.push(Diag::new("undefined_layer", format!("layer '{}' is not defined", e.layer)));
    }
    if let Some(lt) = &e.linetype {
        if !d.linetypes.contains_key(&lt.to_ascii_uppercase()) {
            diags.push(Diag::new("undefined_linetype", format!("linetype '{lt}' is not defined")));
        }
    }
    match &e.geom {
        Geom::Point { at } => check_pt(&mut diags, *at, "point"),
        Geom::Line { a, b } => {
            check_pt(&mut diags, *a, "line start");
            check_pt(&mut diags, *b, "line end");
            if a.dist(*b) <= 1e-6 {
                diags.push(Diag::new("degenerate_geometry", "line has zero length"));
            }
        }
        Geom::Polyline { pts, closed } => {
            if pts.len() < 2 {
                diags.push(Diag::new("degenerate_geometry", "polyline needs at least 2 points"));
            }
            for w in pts.windows(2) {
                if w[0].dist(w[1]) <= 1e-9 {
                    diags.push(Diag::new("degenerate_geometry", "polyline has consecutive duplicate points"));
                    break;
                }
            }
            for p in pts {
                check_pt(&mut diags, *p, "polyline point");
            }
            if *closed && pts.len() >= 3 {
                let a = crate::queries::poly_area(pts);
                if a <= 1e-6 {
                    diags.push(Diag::new("degenerate_geometry", "closed polyline has zero area"));
                }
            }
        }
        Geom::Rect { at, w, h } => {
            check_pt(&mut diags, *at, "rect origin");
            if !w.is_finite() || !h.is_finite() || *w == 0.0 || *h == 0.0 {
                diags.push(Diag::new("degenerate_geometry", "rect width and height must be non-zero"));
            }
        }
        Geom::Circle { center, r } => {
            check_pt(&mut diags, *center, "circle center");
            if !r.is_finite() || *r <= 0.0 {
                diags.push(Diag::new("degenerate_geometry", "circle radius must be > 0"));
            }
        }
        Geom::Arc { center, r, start, end } => {
            check_pt(&mut diags, *center, "arc center");
            if !r.is_finite() || *r <= 0.0 {
                diags.push(Diag::new("degenerate_geometry", "arc radius must be > 0"));
            }
            let diff = ((*end - *start) % 360.0 + 360.0) % 360.0;
            if diff.abs() < 1e-9 {
                diags.push(Diag::new("degenerate_geometry", "arc start and end angles are equal"));
            }
        }
        Geom::Solid { pts } => {
            if pts.len() < 3 {
                diags.push(Diag::new("degenerate_geometry", "solid needs at least 3 points"));
            }
            for p in pts {
                check_pt(&mut diags, *p, "solid point");
            }
        }
        Geom::Hatch(h) => {
            if h.loops.is_empty() {
                diags.push(Diag::new("degenerate_geometry", "hatch has no boundary loop"));
            }
            for (i, lp) in h.loops.iter().enumerate() {
                if lp.len() < 3 {
                    diags.push(Diag::new("degenerate_geometry", format!("hatch loop {i} needs at least 3 points")));
                    continue;
                }
                for p in lp {
                    check_pt(&mut diags, *p, "hatch point");
                }
                if crate::queries::poly_area(lp) <= 1e-6 {
                    diags.push(Diag::new("degenerate_geometry", format!("hatch loop {i} has zero area")));
                }
            }
            if !h.scale.is_finite() || h.scale <= 0.0 {
                diags.push(Diag::new("degenerate_geometry", "hatch scale must be > 0"));
            }
        }
        Geom::Text { text, at, height, .. } => {
            check_pt(&mut diags, *at, "text position");
            if text.trim().is_empty() {
                diags.push(Diag::new("invalid_text", "text content is empty"));
            }
            if !height.is_finite() || *height <= 0.0 {
                diags.push(Diag::new("invalid_text", "text height must be > 0"));
            }
            if let Some(st) = &e.style {
                if !d.text_styles.contains_key(st) {
                    diags.push(Diag::new("undefined_style", format!("text style '{st}' is not defined")));
                }
            }
        }
        Geom::LinearDim(dm) => {
            check_pt(&mut diags, dm.a, "dimension point A");
            check_pt(&mut diags, dm.b, "dimension point B");
            if dm.a.dist(dm.b) <= 1e-9 {
                diags.push(Diag::new("degenerate_dimension", "dimension points A and B coincide"));
            }
            if let Some(st) = &e.style {
                if !d.dim_styles.contains_key(st) {
                    diags.push(Diag::new("undefined_style", format!("dim style '{st}' is not defined")));
                }
            }
            let measured = linear_measured(dm);
            if let Some(exp) = dm.expect {
                let tol = 1e-6 * exp.abs().max(1.0);
                if (measured - exp).abs() > tol {
                    diags.push(Diag::new(
                        "dim_mismatch",
                        format!(
                            "dimension measures {} but expect={} (delta {})",
                            crate::geom::fmt_num(measured),
                            crate::geom::fmt_num(exp),
                            crate::geom::fmt_num(measured - exp)
                        ),
                    ));
                }
            }
        }
        Geom::RadialDim(rd) => {
            check_pt(&mut diags, rd.center, "dimension center");
            if !rd.r.is_finite() || rd.r <= 0.0 {
                diags.push(Diag::new("degenerate_dimension", "radial dimension radius must be > 0"));
            }
            let measured = radial_measured(rd);
            if let Some(exp) = rd.expect {
                let tol = 1e-6 * exp.abs().max(1.0);
                if (measured - exp).abs() > tol {
                    diags.push(Diag::new(
                        "dim_mismatch",
                        format!(
                            "radial dimension measures {} but expect={}",
                            crate::geom::fmt_num(measured),
                            crate::geom::fmt_num(exp)
                        ),
                    ));
                }
            }
        }
        Geom::Leader { pts, text, height } => {
            if pts.len() < 2 {
                diags.push(Diag::new("degenerate_geometry", "leader needs at least 2 points"));
            }
            for p in pts {
                check_pt(&mut diags, *p, "leader point");
            }
            if text.trim().is_empty() {
                diags.push(Diag::new("invalid_text", "leader text is empty"));
            }
            if !height.is_finite() || *height <= 0.0 {
                diags.push(Diag::new("invalid_text", "leader text height must be > 0"));
            }
        }
        Geom::Insert { block, at, scale, .. } => {
            check_pt(&mut diags, *at, "insert point");
            if !d.blocks.contains_key(block) {
                diags.push(Diag::new("undefined_block", format!("block '{block}' is not defined")));
            }
            if !scale.is_finite() || *scale <= 0.0 {
                diags.push(Diag::new("degenerate_geometry", "insert scale must be > 0"));
            }
        }
    }
    diags
}

pub fn validate_drawing(d: &Drawing) -> Vec<Diag> {
    let mut out = Vec::new();
    for it in &d.items {
        for diag in validate_entity(d, &it.ent) {
            let name = if it.name.is_empty() { "<unnamed>" } else { &it.name };
            out.push(Diag::new(&diag.code, format!("{name}: {}", diag.msg)));
        }
    }
    for blk in d.blocks.values() {
        for ent in &blk.items {
            for diag in validate_entity(d, ent) {
                out.push(Diag::new(&diag.code, format!("block '{}': {}", blk.name, diag.msg)));
            }
        }
    }
    out
}