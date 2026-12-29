//! Sculta / general 3D → 2D bridge: project orthographic views and sections into
//! editable chigui 2D entities, with optional automatic dimensions.

pub mod mesh;
pub mod project;
pub mod sculta;

use chigui_core::dim::{auto_callout_lead, diameter_tail, est_text_w};
use chigui_core::entity::{DimKind, Entity, Geom, HAlign, Hatch, LinearDim, RadialDim, RadialKind};
use chigui_core::geom::{fmt_num, BBox, Pt};
use project::{project_meshes, ProjectOptions, ViewKind};
use sculta::{ensure_glb, section_loops_via_sculta, WorkDir};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct ScultaOptions {
    pub views: Vec<ViewKind>,
    pub sections: Vec<f64>,
    pub auto_dim_bbox: bool,
    pub auto_dim_circles: bool,
    pub layer_prefix: String,
    /// Top-left anchor for layout. Default (0, 0).
    pub target: Option<Pt>,
    /// Hatch pattern for sections, e.g. "ANSI31" or "SOLID". None = no hatch fill.
    pub hatch: Option<String>,
    pub hatch_layer: String,
    pub dim_layer: String,
    pub text_layer: String,
    pub feature_deg: f64,
    /// Gap between view boxes in model mm. 0 = auto (≈5% of the view extent; each view
    /// box already reserves room for its own dimensions and callouts).
    pub spacing: f64,
    /// When > 0 (e.g. sheet scale denominator 50), dimension text uses 3.5 * label_scale
    /// and view labels 3.2 * label_scale model mm so they print at paper size.
    /// 0 = auto from view size.
    pub label_scale: f64,
    pub labels: bool,
    pub sculta_bin: Option<String>,
}

impl Default for ScultaOptions {
    fn default() -> Self {
        ScultaOptions {
            views: Vec::new(),
            sections: Vec::new(),
            auto_dim_bbox: false,
            auto_dim_circles: false,
            layer_prefix: "VIEW".into(),
            target: None,
            hatch: Some("ANSI31".into()),
            hatch_layer: "HATCH".into(),
            dim_layer: "DIM".into(),
            text_layer: "TEXT".into(),
            feature_deg: 22.0,
            spacing: 0.0,
            label_scale: 0.0,
            labels: true,
            sculta_bin: None,
        }
    }
}

pub fn scene_bbox(entities: &[Entity]) -> BBox {
    let mut b = BBox::empty();
    for e in entities {
        if let Some(eb) = e.own_bbox() {
            b.add_bbox(eb);
        }
    }
    b
}

fn translate_all(ents: &mut [Entity], dx: f64, dy: f64) {
    for e in ents.iter_mut() {
        e.translate(dx, dy);
    }
}

fn set_layer(ents: &mut [Entity], layer: &str) {
    for e in ents.iter_mut() {
        e.layer = layer.to_string();
    }
}

fn z_layer_suffix(z: f64) -> String {
    fmt_num(z).replace('.', "_").replace('-', "m")
}

/// Sculta's section DXF can repeat the outer boundary loop; keep one copy of each
/// closed loop (identified by its quantised vertex set, independent of start point
/// and winding) so the drawing has no duplicated outlines and the hatch is clean.
fn dedup_loops(loops: Vec<Vec<Pt>>) -> Vec<Vec<Pt>> {
    let mut seen: std::collections::HashSet<Vec<(i64, i64)>> = std::collections::HashSet::new();
    loops
        .into_iter()
        .filter(|lp| {
            let mut key: Vec<(i64, i64)> = lp
                .iter()
                .map(|p| ((p.x * 1e4).round() as i64, (p.y * 1e4).round() as i64))
                .collect();
            key.sort_unstable();
            key.dedup();
            seen.insert(key)
        })
        .collect()
}

/// Model-space text height used for automatic dimensions (matches the 3.5 mm paper
/// text that the CLI / `dimstyle` apply at a given sheet scale).
fn dim_text_h(opts: &ScultaOptions, ext: f64) -> f64 {
    if opts.label_scale > 0.0 {
        opts.label_scale * 3.5
    } else {
        (ext * 0.032).max(3.5)
    }
}

fn label_height(opts: &ScultaOptions, ext: f64) -> f64 {
    if opts.label_scale > 0.0 {
        opts.label_scale * 3.2
    } else {
        (ext * 0.035).max(3.5)
    }
}

fn view_gap(opts: &ScultaOptions, ext: f64) -> f64 {
    if opts.spacing > 0.0 {
        opts.spacing
    } else {
        (ext * 0.05).max(25.0)
    }
}

/// Build annotations for one orthographic view whose geometry has been normalised to
/// the local box `(0,0)-(w,h)`: view label, optional outer bbox dimensions, and
/// optional hole diameter callouts.
///
/// Circle dimensions are grouped by diameter (`4×Φ500`). Every circle group is
/// called out into the blank side margin: the diameter dimension line passes through
/// the centre with two outside arrows pointing inward, crosses the rim outward to an
/// oblique elbow (never horizontal/vertical), then a horizontal shoulder with the
/// text in the blank margin. The returned union bbox includes everything, so the
/// two-pass layout reserves that blank margin automatically.
fn annotate_view(
    label: &str,
    opts: &ScultaOptions,
    w: f64,
    h: f64,
    circles: &[(Pt, f64)],
) -> (Vec<Entity>, BBox) {
    let mut ann: Vec<Entity> = Vec::new();
    let mut ub = BBox::empty();
    ub.add_pt(Pt::new(0.0, 0.0));
    ub.add_pt(Pt::new(w, h));
    let view_ext = w.max(h);
    let th = dim_text_h(opts, view_ext);
    let lh = label_height(opts, view_ext);

    if opts.labels {
        let mut t = Entity::new(Geom::Text {
            text: label.to_string(),
            at: Pt::new(w * 0.5, h + lh * 0.9),
            height: lh,
            rot: 0.0,
            align: HAlign::Center,
        });
        t.layer = opts.text_layer.clone();
        let tw = est_text_w(label, lh);
        ub.add_pt(Pt::new(w * 0.5 - tw * 0.5, h + lh * 0.9 - lh * 0.5));
        ub.add_pt(Pt::new(w * 0.5 + tw * 0.5, h + lh * 0.9 + lh * 0.5));
        ann.push(t);
    }

    if opts.auto_dim_bbox {
        let gap = (view_ext * 0.09).max(8.0);
        let off = -gap * 1.6;
        let mut d1 = Entity::new(Geom::LinearDim(LinearDim {
            a: Pt::new(0.0, 0.0),
            b: Pt::new(w, 0.0),
            offset: off,
            kind: DimKind::Horizontal,
            text: None,
            expect: None,
        }));
        d1.layer = opts.dim_layer.clone();
        let mut d2 = Entity::new(Geom::LinearDim(LinearDim {
            a: Pt::new(0.0, 0.0),
            b: Pt::new(0.0, h),
            offset: off,
            kind: DimKind::Vertical,
            text: None,
            expect: None,
        }));
        d2.layer = opts.dim_layer.clone();
        ann.push(d1);
        ann.push(d2);
        let m = gap * 1.6 + th * 1.4;
        ub.add_pt(Pt::new(-m, -m));
    }

    if opts.auto_dim_circles && !circles.is_empty() {
        // Group equal diameters so a pattern of identical holes gets one clean callout.
        let mut groups: BTreeMap<i64, (f64, Vec<Pt>)> = BTreeMap::new();
        for &(c, r) in circles {
            let key = (r * 1000.0).round() as i64;
            groups.entry(key).or_insert_with(|| (r, Vec::new())).1.push(c);
        }
        let mut order: Vec<(f64, Vec<Pt>)> = groups.into_values().collect();
        order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut used: Vec<(bool, f64)> = Vec::new();

        for (r, centers) in order {
            let n = centers.len();
            // Projected radii carry small numeric noise (e.g. 250.000005); clean the
            // diameter for the label so callouts read "4×Φ500" instead of "4×Φ500.00002".
            let dia = fmt_num({
                let d = ((2.0 * r) * 1000.0).round() / 1000.0;
                if (d - d.round()).abs() < 1e-4 {
                    d.round()
                } else {
                    d
                }
            });
            let label = if n > 1 {
                format!("{n}×Φ{dia}")
            } else {
                format!("Φ{dia}")
            };
            let tw = est_text_w(&label, th);

            // Mechanical drawing standard: every circle group (including large bores)
            // is called out outside the circle into the blank side margin — never
            // with text inside the circle.
            let mean_x: f64 = centers.iter().map(|c| c.x).sum::<f64>() / n as f64;
            let to_right = if (mean_x - w * 0.5).abs() < 1e-9 {
                true
            } else {
                mean_x > w * 0.5
            };
            let gap_out = (th * 0.55).max(view_ext * 0.015);
            // Mechanical drawing: a circle's diameter line must not be horizontal or
            // vertical. Route the leader 30° below horizontal into the side blank
            // margin; the elbow sits outside the view edge and lower than the
            // representative circle, and the shoulder stays horizontal in blank space.
            const COS30: f64 = 0.866_025_403_784_438_6;
            const SIN30: f64 = 0.5;
            let arrow_est = th * 2.5 / 3.5;
            let edge_x = if to_right { w + gap_out } else { -gap_out };
            // Candidate circles ordered nearest the chosen side first, lowest on
            // ties. Prefer the lower hole so the callout stays clear of side-mounted
            // pitch dimensions, but skip a candidate whose elbow would collide with
            // an earlier callout on the same side (e.g. a central bore's callout).
            let mut cands = centers.clone();
            cands.sort_by(|a, b| {
                let ax = if to_right { -a.x } else { a.x };
                let bx = if to_right { -b.x } else { b.x };
                ax.partial_cmp(&bx)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
            });
            // Same minimum clearance as dim.rs so the layout bbox matches core geometry.
            let min_dist = r + auto_callout_lead(r, th).max(arrow_est * 1.6);
            let dir_x = if to_right { COS30 } else { -COS30 };
            let conflicts = |cy: f64| {
                used.iter()
                    .any(|&(ur, uy)| ur == to_right && (uy - cy).abs() < th * 1.9)
            };
            let mut picked = None;
            for &c in &cands {
                let dx0 = (edge_x - c.x).abs();
                let d = (dx0 / COS30).max(min_dist);
                let cy = c.y - SIN30 * d;
                if !conflicts(cy) {
                    picked = Some((c, d));
                    break;
                }
            }
            let (rep, mut dist) = match picked {
                Some(v) => v,
                None => {
                    let c = cands[0];
                    let dx0 = (edge_x - c.x).abs();
                    (c, (dx0 / COS30).max(min_dist))
                }
            };
            let step = th * 2.0;
            for _ in 0..32 {
                let cy = rep.y - SIN30 * dist;
                if conflicts(cy) {
                    // Slide further down the same 30° ray: stays oblique and clears earlier callouts.
                    dist += step / SIN30;
                } else {
                    break;
                }
            }
            let elbow = Pt::new(rep.x + dir_x * dist, rep.y - SIN30 * dist);
            used.push((to_right, elbow.y));
            let ang = (elbow.y - rep.y).atan2(elbow.x - rep.x).to_degrees();

            // Union bounds: elbow, shoulder end and text box (same formulas as dim.rs).
            let pad = th * 0.45;
            let side = if elbow.x >= rep.x { 1.0 } else { -1.0 };
            let sh_end = Pt::new(elbow.x + side * (tw + 2.0 * pad), elbow.y);
            // Auto dimensions keep the standard text_gap/text_h ratio (0.8 / 3.5).
            let gap_est = th * 0.8 / 3.5;
            let text_y = elbow.y + th * 0.5 + gap_est;
            let text_x = elbow.x + side * (tw * 0.5 + pad);
            ub.add_pt(elbow);
            ub.add_pt(sh_end);
            ub.add_pt(Pt::new(text_x - tw * 0.5, text_y - th * 0.5));
            ub.add_pt(Pt::new(text_x + tw * 0.5, text_y + th * 0.5));
            // Diameter dimension line overshoots the far side of the circle by a tail;
            // include that endpoint so a hole close to the view border still reserves it.
            let dl = dist;
            if dl > 1e-9 {
                let ux = dir_x;
                let uy = -SIN30;
                let tail = diameter_tail(r, arrow_est);
                ub.add_pt(Pt::new(rep.x - ux * (r + tail), rep.y - uy * (r + tail)));
            }

            let mut d = Entity::new(Geom::RadialDim(RadialDim {
                center: rep,
                r,
                angle: ang,
                kind: RadialKind::Diameter,
                text: Some(label),
                expect: Some(2.0 * r),
                leader: Some(elbow),
            }));
            d.layer = opts.dim_layer.clone();
            ann.push(d);
        }
    }

    (ann, ub)
}

/// Project a 3D file (`.sculta`, `.glb`, `.stl`, `.obj`, or anything sculta can convert)
/// into 2D entities laid out on the drawing plane.
pub fn project_file(input: &std::path::Path, opts: &ScultaOptions) -> Result<Vec<Entity>, String> {
    if !input.is_file() {
        return Err(format!("input not found: {}", input.display()));
    }
    let work = WorkDir::new()?;
    let ext = input.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let meshes = match ext.as_str() {
        "glb" | "stl" | "obj" => mesh::load_mesh_file(input)?,
        _ => {
            let glb = ensure_glb(input, &work.path, opts.sculta_bin.as_deref())?;
            let bytes = std::fs::read(&glb).map_err(|e| format!("read {}: {e}", glb.display()))?;
            mesh::read_glb(&bytes, true)?
        }
    };
    if meshes.is_empty() {
        return Err("no meshes found in input".into());
    }

    let start_x = opts.target.map(|p| p.x).unwrap_or(0.0);
    let top_y = opts.target.map(|p| p.y).unwrap_or(0.0);
    let mut out: Vec<Entity> = Vec::new();
    let mut cursor_x = start_x;
    let row_top = top_y;
    let mut row_h = 0.0f64;
    let mut max_view_ext = 0.0f64;

    // ---- Views (two-pass per view: normalise → annotate → shift by union box)
    for &vk in &opts.views {
        let mut ents = project_meshes(
            &meshes,
            &ProjectOptions { view: vk, feature_deg: opts.feature_deg, hlr: true },
        );
        if ents.is_empty() {
            continue;
        }
        let bb = scene_bbox(&ents);
        let w = bb.width();
        let h = bb.height();
        // Normalise geometry so the view bbox is (0,0)-(w,h).
        translate_all(&mut ents, -bb.min.x, -bb.min.y);
        let layer = format!("{}_{}", opts.layer_prefix, vk.name());
        set_layer(&mut ents, &layer);
        let circles: Vec<(Pt, f64)> = ents
            .iter()
            .filter_map(|e| match &e.geom {
                Geom::Circle { center, r } => Some((*center, *r)),
                _ => None,
            })
            .collect();
        let (mut ann, ub) = annotate_view(vk.name(), opts, w, h, &circles);
        let ox = cursor_x - ub.min.x;
        let oy = row_top - ub.max.y;
        translate_all(&mut ann, ox, oy);
        translate_all(&mut ents, ox, oy);
        out.extend(ann);
        out.extend(ents);
        row_h = row_h.max(ub.height());
        let view_ext = w.max(h);
        max_view_ext = max_view_ext.max(view_ext);
        cursor_x += ub.width() + view_gap(opts, view_ext);
    }

    // ---- Sections (next row, same two-pass placement)
    if !opts.sections.is_empty() {
        let row_gap = if opts.spacing > 0.0 {
            opts.spacing
        } else {
            (max_view_ext * 0.08).max(30.0)
        };
        let sec_top = if opts.views.is_empty() {
            top_y
        } else {
            row_top - row_h - row_gap
        };
        let mut sec_x = start_x;
        for &z in &opts.sections {
            let loops = dedup_loops(section_loops_via_sculta(input, z, &work.path, opts.sculta_bin.as_deref())?);
            let mut group: Vec<Entity> = Vec::new();
            let sec_layer = format!("SECTION_Z{}", z_layer_suffix(z));
            for lp in &loops {
                let mut p = Entity::new(Geom::Polyline { pts: lp.clone(), closed: true });
                p.layer = sec_layer.clone();
                group.push(p);
            }
            let bb = scene_bbox(&group);
            let sec_ext = bb.width().max(bb.height());
            if let Some(pat) = &opts.hatch {
                let solid = pat.eq_ignore_ascii_case("SOLID");
                let hscale = ((sec_ext / 84.0).max(0.6) * 10.0).round() / 10.0;
                let mut h = Entity::new(Geom::Hatch(Hatch {
                    loops: loops.clone(),
                    pattern: pat.to_uppercase(),
                    scale: hscale,
                    angle: 0.0,
                    solid,
                }));
                h.layer = opts.hatch_layer.clone();
                group.push(h);
            }
            // Normalise, then build label / bbox dims / union bbox.
            translate_all(&mut group, -bb.min.x, -bb.min.y);
            let w = bb.width();
            let h = bb.height();
            let mut ann: Vec<Entity> = Vec::new();
            let mut ub = BBox::empty();
            ub.add_pt(Pt::new(0.0, 0.0));
            ub.add_pt(Pt::new(w, h));
            let th = dim_text_h(opts, sec_ext);
            let lh = label_height(opts, sec_ext);
            if opts.labels {
                let label = format!("SECTION Z={}", fmt_num(z));
                let mut t = Entity::new(Geom::Text {
                    text: label.clone(),
                    at: Pt::new(w * 0.5, h + lh * 0.9),
                    height: lh,
                    rot: 0.0,
                    align: HAlign::Center,
                });
                t.layer = opts.text_layer.clone();
                let tw = est_text_w(&label, lh);
                ub.add_pt(Pt::new(w * 0.5 - tw * 0.5, h + lh * 0.9 - lh * 0.5));
                ub.add_pt(Pt::new(w * 0.5 + tw * 0.5, h + lh * 0.9 + lh * 0.5));
                ann.push(t);
            }
            if opts.auto_dim_bbox {
                let gap = (sec_ext * 0.09).max(8.0);
                let off = -gap * 1.6;
                let mut d1 = Entity::new(Geom::LinearDim(LinearDim {
                    a: Pt::new(0.0, 0.0),
                    b: Pt::new(w, 0.0),
                    offset: off,
                    kind: DimKind::Horizontal,
                    text: None,
                    expect: None,
                }));
                d1.layer = opts.dim_layer.clone();
                let mut d2 = Entity::new(Geom::LinearDim(LinearDim {
                    a: Pt::new(0.0, 0.0),
                    b: Pt::new(0.0, h),
                    offset: off,
                    kind: DimKind::Vertical,
                    text: None,
                    expect: None,
                }));
                d2.layer = opts.dim_layer.clone();
                ann.push(d1);
                ann.push(d2);
                let m = gap * 1.6 + th * 1.4;
                ub.add_pt(Pt::new(-m, -m));
            }
            let ox = sec_x - ub.min.x;
            let oy = sec_top - ub.max.y;
            translate_all(&mut ann, ox, oy);
            translate_all(&mut group, ox, oy);
            out.extend(ann);
            out.extend(group);
            sec_x += ub.width() + view_gap(opts, sec_ext);
        }
    }

    if out.is_empty() {
        return Err("nothing was projected (no views and no sections produced geometry)".into());
    }
    Ok(out)
}

/// 3D mesh data available to callers that want raw sizes (for tests / observations).
pub fn load_input_meshes(input: &std::path::Path) -> Result<Vec<mesh::Mesh>, String> {
    let work = WorkDir::new()?;
    let ext = input.extension().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "glb" => {
            let bytes = std::fs::read(input).map_err(|e| format!("read {}: {e}", input.display()))?;
            mesh::read_glb(&bytes, true)
        }
        "stl" | "obj" => mesh::load_mesh_file(input),
        _ => {
            let glb = ensure_glb(input, &work.path, None)?;
            let bytes = std::fs::read(&glb).map_err(|e| format!("read {}: {e}", glb.display()))?;
            mesh::read_glb(&bytes, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_are_grouped_and_small_holes_callout_to_blank_margin() {
        let opts = ScultaOptions {
            auto_dim_circles: true,
            label_scale: 50.0,
            ..Default::default()
        };
        // 4 corner holes Φ500 + centre bore Φ1000 on a 4000 x 2000 top view.
        let circles = vec![
            (Pt::new(600.0, 600.0), 250.0),
            (Pt::new(3400.0, 600.0), 250.0),
            (Pt::new(600.0, 1400.0), 250.0),
            (Pt::new(3400.0, 1400.0), 250.0),
            (Pt::new(2000.0, 1000.0), 500.0),
        ];
        let (ann, ub) = annotate_view("TOP", &opts, 4000.0, 2000.0, &circles);
        let dims: Vec<&RadialDim> = ann
            .iter()
            .filter_map(|e| match &e.geom {
                Geom::RadialDim(rd) => Some(rd),
                _ => None,
            })
            .collect();
        assert_eq!(dims.len(), 2, "4 equal holes + bore must become 2 dimensions");
        // Mechanical drawing: even the Φ1000 bore is called out into the blank margin.
        let bore = dims.iter().find(|d| d.r > 400.0).unwrap();
        assert_eq!(bore.text.as_deref(), Some("Φ1000"));
        let bore_elbow = bore.leader.expect("large bore also uses an outside callout");
        assert!(bore_elbow.x > 4000.0, "bore elbow outside the view: {bore_elbow:?}");
        assert!(
            (bore_elbow.y - bore.center.y).abs() > 1e-6,
            "bore diameter line must not be horizontal/vertical: {bore_elbow:?} vs {:?}",
            bore.center
        );
        // 4 x Φ500 grouped callout routed into the right blank margin, from the
        // bottom-most hole so the downward leader stays clear of the part/array.
        let grp = dims.iter().find(|d| d.r < 400.0).unwrap();
        assert_eq!(grp.text.as_deref(), Some("4×Φ500"));
        assert_eq!(grp.center.y, 600.0, "callout anchors on the lowest hole");
        let elbow = grp.leader.expect("grouped callout needs an elbow");
        assert!(elbow.y < grp.center.y, "leader runs downward to blank margin");
        assert!(elbow.x > 4000.0, "elbow is outside the view: {elbow:?}");
        assert!(elbow.x < 4000.0 + 400.0, "elbow stays close to the view");
        assert!(
            (elbow.y - grp.center.y).abs() > 1e-6,
            "grouped hole diameter line must not be horizontal/vertical: {elbow:?} vs {:?}",
            grp.center
        );
        // Union bbox reserves room for the callout text, so layout pushes neighbours away.
        assert!(ub.max.x > elbow.x + 800.0, "text/shoulder reserved in layout: {:?}", ub.max);
        assert_eq!(ub.min.x, 0.0);
    }

    #[test]
    fn duplicate_section_loops_are_removed() {
        let sq = vec![
            Pt::new(0.0, 0.0),
            Pt::new(10.0, 0.0),
            Pt::new(10.0, 10.0),
            Pt::new(0.0, 10.0),
        ];
        let rotated = vec![sq[2], sq[3], sq[0], sq[1]];
        let hole = vec![
            Pt::new(2.0, 2.0),
            Pt::new(4.0, 2.0),
            Pt::new(4.0, 4.0),
            Pt::new(2.0, 4.0),
        ];
        let out = dedup_loops(vec![sq, rotated, hole]);
        assert_eq!(out.len(), 2, "duplicate outer loop collapsed, hole kept");
    }

    #[test]
    fn grouped_callout_picks_another_row_when_lower_elbow_collides() {
        let opts = ScultaOptions {
            auto_dim_circles: true,
            label_scale: 100.0,
            ..Default::default()
        };
        // Large bore callout sits between the two hole rows; the lowest hole's
        // elbow would crowd it, so the group must fall back to the upper row
        // instead of sliding all the way down/right and blowing out the sheet.
        let circles = vec![
            (Pt::new(600.0, 600.0), 250.0),
            (Pt::new(3400.0, 600.0), 250.0),
            (Pt::new(600.0, 1400.0), 250.0),
            (Pt::new(3400.0, 1400.0), 250.0),
            (Pt::new(2000.0, 1000.0), 500.0),
        ];
        let (ann, ub) = annotate_view("TOP", &opts, 4000.0, 2000.0, &circles);
        let grp = ann
            .iter()
            .find_map(|e| match &e.geom {
                Geom::RadialDim(rd) if rd.r < 400.0 => Some(rd),
                _ => None,
            })
            .expect("grouped hole callout");
        assert_eq!(grp.center.y, 1400.0, "upper row avoids the bore callout");
        let elbow = grp.leader.expect("elbow");
        assert!(elbow.x < 4000.0 + 1200.0, "no runaway slide to the right: {elbow:?}");
        assert!(ub.width() < 4000.0 + 2400.0, "sheet width stays bounded");
    }

    #[test]
    fn small_single_hole_without_room_becomes_callout() {
        let opts = ScultaOptions {
            auto_dim_circles: true,
            label_scale: 50.0,
            ..Default::default()
        };
        let circles = vec![(Pt::new(10.0, 10.0), 4.0)];
        let (ann, ub) = annotate_view("TOP", &opts, 100.0, 40.0, &circles);
        let rd = ann
            .iter()
            .find_map(|e| match &e.geom {
                Geom::RadialDim(rd) => Some(rd.clone()),
                _ => None,
            })
            .expect("one radial dim");
        let elbow = rd.leader.expect("small hole uses a callout leader");
        assert!(elbow.x > 100.0 || elbow.x < 0.0, "elbow in blank margin");
        assert!(
            (elbow.y - rd.center.y).abs() > 1e-6,
            "small-hole diameter line is oblique, never horizontal/vertical"
        );
        assert!(ub.width() > 100.0);
    }
}