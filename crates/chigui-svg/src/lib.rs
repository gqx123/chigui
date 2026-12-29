//! SVG 1.1 writer for chigui drawings.

use chigui_core::dim::{linear_graphics, radial_graphics};
use chigui_core::doc::Drawing;
use chigui_core::entity::{Entity, Geom};
use chigui_core::geom::{fmt_num, Pt};
use chigui_core::hatch::hatch_lines;
use chigui_core::style::Color;
use std::fmt::Write as _;

pub struct SvgOptions {
    pub margin: f64,
}

impl Default for SvgOptions {
    fn default() -> Self {
        SvgOptions { margin: 10.0 }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn n(v: f64) -> String {
    if v.abs() < 0.0005 {
        return "0".into();
    }
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}

struct Map {
    k: f64,
    ox: f64,
    oy: f64,
    /// Minimum stroke width in user units (keeps hairline strokes visible when a large model is fit to screen).
    min_lw: f64,
}

impl Map {
    fn x(&self, x: f64) -> f64 {
        self.ox + x * self.k
    }
    fn y(&self, y: f64) -> f64 {
        self.oy - y * self.k
    }
    fn p(&self, p: Pt) -> (f64, f64) {
        (self.x(p.x), self.y(p.y))
    }
}

/// Check whether the model fits the sheet drawing area at the sheet's scale.
pub fn sheet_fit_warning(d: &Drawing) -> Option<String> {
    let sh = d.sheet()?;
    let bb = d.bbox();
    if bb.is_empty() {
        return None;
    }
    let (x0, y0, x1, y1) = sh.draw_area();
    let need_w = bb.width() / sh.scale_den;
    let need_h = bb.height() / sh.scale_den;
    let avail_w = x1 - x0;
    let avail_h = y1 - y0;
    if need_w > avail_w + 0.01 || need_h > avail_h + 0.01 {
        Some(format!(
            "drawing {} x {} mm at 1:{} exceeds the {} drawing area {} x {} mm",
            fmt_num(need_w),
            fmt_num(need_h),
            fmt_num(sh.scale_den),
            sh.preset,
            fmt_num(avail_w),
            fmt_num(avail_h)
        ))
    } else {
        None
    }
}

pub fn render_svg(d: &Drawing, opts: &SvgOptions) -> String {
    let bb = d.bbox();
    let k_only = 1.0;
    let (page_w, page_h, map, sheet_mode): (f64, f64, Map, bool) = if let Some(sh) = d.sheet() {
        let k = k_only / sh.scale_den;
        let (x0, y0, x1, y1) = sh.draw_area();
        let (cx, cy) = if bb.is_empty() {
            ((x0 + x1) * 0.5, (y0 + y1) * 0.5)
        } else {
            (bb.center().x, bb.center().y)
        };
        let ox = (x0 + x1) * 0.5 - cx * k;
        let oy = (y0 + y1) * 0.5 + cy * k;
        (sh.width, sh.height, Map { k, ox, oy, min_lw: 0.16 }, true)
    } else {
        let (bw, bh) = if bb.is_empty() { (100.0, 60.0) } else { (bb.width(), bb.height()) };
        let m = opts.margin;
        let page_w = bw + 2.0 * m;
        let page_h = bh + 2.0 * m;
        let (cx, cy) = if bb.is_empty() { (50.0, 30.0) } else { (bb.center().x, bb.center().y) };
        let ox = page_w * 0.5 - cx;
        let oy = page_h * 0.5 + cy;
        let min_lw = (page_w.max(page_h) * 0.00065).max(0.15);
        (page_w, page_h, Map { k: 1.0, ox, oy, min_lw }, false)
    };

    let mut s = String::new();
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}mm" height="{}mm" viewBox="0 0 {} {}">"#,
        n(page_w),
        n(page_h),
        n(page_w),
        n(page_h)
    );
    let _ = writeln!(s, r##"<rect x="0" y="0" width="{}" height="{}" fill="#ffffff"/>"##, n(page_w), n(page_h));
    if sheet_mode {
        draw_sheet_frame(d, &mut s);
    }

    // Expand inserts and group by layer.
    let mut groups: std::collections::BTreeMap<String, Vec<Entity>> = std::collections::BTreeMap::new();
    for it in &d.items {
        if matches!(it.ent.geom, Geom::Insert { .. }) {
            for ex in d.expand_insert(&it.ent) {
                groups.entry(ex.layer.clone()).or_default().push(ex);
            }
        } else {
            groups.entry(it.ent.layer.clone()).or_default().push(it.ent.clone());
        }
    }

    for (layer, ents) in &groups {
        let ly = d.layers.get(layer);
        let color = ly.map(|l| l.color).unwrap_or(Color::BLACK);
        let lw = ly.map(|l| l.lw).unwrap_or(0.25);
        let lt = ly.map(|l| l.linetype.clone()).unwrap_or_else(|| "CONTINUOUS".into());
        let dash = dash_attr(d, &lt, &map);
        let _ = writeln!(
            s,
            r#"<g id="layer-{}" fill="none" stroke="{}" stroke-width="{}" stroke-linecap="round" stroke-linejoin="round"{}>"#,
            esc(layer),
            color.hex(),
            n(lw),
            dash
        );
        for e in ents {
            draw_entity(d, e, &map, &mut s);
        }
        s.push_str("</g>\n");
    }

    if sheet_mode {
        draw_title_block(d, &mut s);
    }
    s.push_str("</svg>\n");
    s
}

fn dash_attr(d: &Drawing, lt: &str, map: &Map) -> String {
    let key = lt.to_ascii_uppercase();
    if let Some(l) = d.linetypes.get(&key) {
        if !l.pattern.is_empty() {
            let parts: Vec<String> = l.pattern.iter().map(|v| n(v.abs() * map.k)).collect();
            return format!(r#" stroke-dasharray="{}""#, parts.join(" "));
        }
    }
    String::new()
}

fn draw_entity(d: &Drawing, e: &Entity, map: &Map, s: &mut String) {
    let col = d.layer_color(e);
    let hex = col.hex();
    let lw = d.layer_lw(e).max(map.min_lw);
    let lt = d.layer_linetype(e);
    let dash = dash_attr(d, &lt, map);
    let style_attr = format!(
        " stroke=\"{}\" stroke-width=\"{}\"{}",
        hex,
        n(lw),
        dash
    );
    match &e.geom {
        Geom::Point { at } => {
            let (x, y) = map.p(*at);
            let r = 0.6_f64.max(lw * 2.0);
            let _ = writeln!(s, r#"<path d="M{} {} h{} M{} {} v{}"{} />"#, n(x - r), n(y), n(2.0 * r), n(x), n(y - r), n(2.0 * r), style_attr);
        }
        Geom::Line { a, b } => {
            let (x1, y1) = map.p(*a);
            let (x2, y2) = map.p(*b);
            let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{} />"#, n(x1), n(y1), n(x2), n(y2), style_attr);
        }
        Geom::Polyline { pts, closed } => {
            let pts_s: Vec<String> = pts.iter().map(|p| {
                let (x, y) = map.p(*p);
                format!("{},{}", n(x), n(y))
            }).collect();
            let tag = if *closed { "polygon" } else { "polyline" };
            let _ = writeln!(s, "<{tag} points=\"{}\"{} />", pts_s.join(" "), style_attr);
        }
        Geom::Rect { at, w, h } => {
            let x0 = at.x.min(at.x + w);
            let y0 = at.y.min(at.y + h);
            let (px, py) = map.p(Pt::new(x0, y0 + h.abs()));
            let _ = writeln!(
                s,
                r#"<rect x="{}" y="{}" width="{}" height="{}"{} />"#,
                n(px),
                n(py),
                n(w.abs() * map.k),
                n(h.abs() * map.k),
                style_attr
            );
        }
        Geom::Circle { center, r } => {
            let (cx, cy) = map.p(*center);
            let _ = writeln!(s, r#"<circle cx="{}" cy="{}" r="{}"{} />"#, n(cx), n(cy), n(r * map.k), style_attr);
        }
        Geom::Arc { center, r, start, end } => {
            let mut sweep = end - start;
            while sweep <= 0.0 {
                sweep += 360.0;
            }
            while sweep > 360.0 {
                sweep -= 360.0;
            }
            let a0 = start.to_radians();
            let a1 = end.to_radians();
            let p0 = Pt::new(center.x + r * a0.cos(), center.y + r * a0.sin());
            let p1 = Pt::new(center.x + r * a1.cos(), center.y + r * a1.sin());
            let (x0, y0) = map.p(p0);
            let (x1, y1) = map.p(p1);
            let large = if sweep > 180.0 { 1 } else { 0 };
            let _ = writeln!(
                s,
                r#"<path d="M{} {} A{} {} 0 {} 0 {} {}"{} />"#,
                n(x0), n(y0), n(r * map.k), n(r * map.k), large, n(x1), n(y1), style_attr
            );
        }
        Geom::Solid { pts } => {
            let pts_s: Vec<String> = pts.iter().map(|p| {
                let (x, y) = map.p(*p);
                format!("{},{}", n(x), n(y))
            }).collect();
            let _ = writeln!(s, r#"<polygon points="{}" fill="{}" stroke="none"/>"#, pts_s.join(" "), hex);
        }
        Geom::Hatch(h) => {
            if h.solid {
                let mut path = String::new();
                for lp in &h.loops {
                    for (i, p) in lp.iter().enumerate() {
                        let (x, y) = map.p(*p);
                        let _ = write!(path, "{}{} {}", if i == 0 { "M" } else { "L" }, n(x), n(y));
                        let _ = write!(path, " ");
                    }
                    path.push('Z');
                }
                let _ = writeln!(s, r#"<path d="{}" fill="{}" fill-rule="evenodd" stroke="none"/>"#, path.trim(), hex);
            } else {
                let lines = hatch_lines(&h.loops, &h.pattern, h.scale, h.angle);
                for (a, b) in lines {
                    let (x1, y1) = map.p(a);
                    let (x2, y2) = map.p(b);
                    let _ = writeln!(
                        s,
                        r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="{}" stroke-width="{}"/>"#,
                        n(x1), n(y1), n(x2), n(y2), hex, n((0.13_f64).max(map.min_lw * 0.75).max(lw * 0.5))
                    );
                }
            }
        }
        Geom::Text { text, at, height, rot, align } => {
            let ts = d.text_style_for(e);
            let (x, y) = map.p(*at);
            let anchor = match align {
                chigui_core::HAlign::Left => "start",
                chigui_core::HAlign::Center | chigui_core::HAlign::Middle => "middle",
                chigui_core::HAlign::Right => "end",
            };
            let baseline = match align {
                chigui_core::HAlign::Middle => "central",
                _ => "alphabetic",
            };
            let tr = if rot.abs() > 1e-9 {
                format!(r#" transform="rotate({} {} {})""#, n(-rot), n(x), n(y))
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                r#"<text x="{}" y="{}" font-family="{}" font-size="{}" text-anchor="{}" dominant-baseline="{}" fill="{}" stroke="none"{}>{}</text>"#,
                n(x), n(y), font_stack(&ts.font), n(height * map.k), anchor, baseline, hex, tr, esc(text)
            );
        }
        Geom::LinearDim(dm) => {
            let st = d.dim_style_for(e);
            let g = linear_graphics(dm, st, d.units);
            for (a, b) in &g.lines {
                let (x1, y1) = map.p(*a);
                let (x2, y2) = map.p(*b);
                let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{} />"#, n(x1), n(y1), n(x2), n(y2), style_attr);
            }
            for tri in &g.arrows {
                let pts: Vec<String> = tri.iter().map(|p| {
                    let (x, y) = map.p(*p);
                    format!("{},{}", n(x), n(y))
                }).collect();
                let _ = writeln!(s, r#"<polygon points="{}" fill="{}" stroke="none"/>"#, pts.join(" "), hex);
            }
            let (tx, ty) = map.p(g.text_pos);
            let tr = if g.text_rot.abs() > 1e-9 {
                format!(r#" transform="rotate({} {} {})""#, n(-g.text_rot), n(tx), n(ty))
            } else {
                String::new()
            };
            let _ = writeln!(
                s,
                r#"<text x="{}" y="{}" font-family="{}" font-size="{}" text-anchor="middle" dominant-baseline="central" fill="{}" stroke="none"{}>{}</text>"#,
                n(tx), n(ty), font_stack("Microsoft YaHei"), n(g.text_h * map.k), hex, tr, esc(&g.text)
            );
        }
        Geom::RadialDim(rd) => {
            let st = d.dim_style_for(e);
            let g = radial_graphics(rd, st, d.units);
            for (a, b) in &g.lines {
                let (x1, y1) = map.p(*a);
                let (x2, y2) = map.p(*b);
                let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{} />"#, n(x1), n(y1), n(x2), n(y2), style_attr);
            }
            for tri in &g.arrows {
                let pts: Vec<String> = tri.iter().map(|p| {
                    let (x, y) = map.p(*p);
                    format!("{},{}", n(x), n(y))
                }).collect();
                let _ = writeln!(s, r#"<polygon points="{}" fill="{}" stroke="none"/>"#, pts.join(" "), hex);
            }
            let (tx, ty) = map.p(g.text_pos);
            let _ = writeln!(
                s,
                r#"<text x="{}" y="{}" font-family="{}" font-size="{}" text-anchor="middle" dominant-baseline="central" fill="{}" stroke="none">{}</text>"#,
                n(tx), n(ty), font_stack("Microsoft YaHei"), n(g.text_h * map.k), hex, esc(&g.text)
            );
        }
        Geom::Leader { pts, text, height } => {
            let ps: Vec<String> = pts.iter().map(|p| {
                let (x, y) = map.p(*p);
                format!("{},{}", n(x), n(y))
            }).collect();
            let _ = writeln!(s, r#"<polyline points="{}"{} />"#, ps.join(" "), style_attr);
            if let Some(last) = pts.last() {
                let (x, y) = map.p(Pt::new(last.x + *height * 0.3, last.y));
                let _ = writeln!(
                    s,
                    r#"<text x="{}" y="{}" font-family="{}" font-size="{}" text-anchor="start" dominant-baseline="middle" fill="{}" stroke="none">{}</text>"#,
                    n(x), n(y), font_stack("Microsoft YaHei"), n(height * map.k), hex, esc(text)
                );
            }
        }
        Geom::Insert { .. } => {}
    }
}

fn font_stack(font: &str) -> String {
    if font.eq_ignore_ascii_case("txt") || font.eq_ignore_ascii_case("standard") {
        "'Microsoft YaHei','PingFang SC','Noto Sans CJK SC',Arial,sans-serif".into()
    } else {
        format!("'{}','Microsoft YaHei','PingFang SC',Arial,sans-serif", font.replace('\'', ""))
    }
}

fn draw_sheet_frame(d: &Drawing, s: &mut String) {
    let Some(sh) = d.sheet() else { return };
    let m = sh.margin;
    let _ = writeln!(
        s,
        r##"<g id="sheet-frame" fill="none" stroke="#111111" stroke-width="0.5"><rect x="{}" y="{}" width="{}" height="{}"/><rect x="3" y="3" width="{}" height="{}" stroke-width="0.25"/></g>"##,
        n(m),
        n(m),
        n(sh.width - 2.0 * m),
        n(sh.height - 2.0 * m),
        n(sh.width - 6.0),
        n(sh.height - 6.0)
    );
}

fn draw_title_block(d: &Drawing, s: &mut String) {
    let Some(sh) = d.sheet() else { return };
    let m = sh.margin;
    let tb_h = 32.0;
    let x0 = m;
    let x1 = sh.width - m;
    let y0 = m;
    let y1 = m + tb_h;
    let _ = writeln!(
        s,
        r##"<g id="title-block" fill="none" stroke="#111111" stroke-width="0.35"><rect x="{}" y="{}" width="{}" height="{}"/>"##,
        n(x0),
        n(y0),
        n(x1 - x0),
        n(tb_h)
    );
    // vertical dividers: 4 columns: name (wide), dwg no, material, scale/author
    let col1 = x0 + (x1 - x0) * 0.46;
    let col2 = x0 + (x1 - x0) * 0.66;
    let col3 = x0 + (x1 - x0) * 0.84;
    for x in [col1, col2, col3] {
        let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"/>"#, n(x), n(y0), n(x), n(y1));
    }
    let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"/>"#, n(x0), n(y0 + tb_h * 0.5), n(x1), n(y0 + tb_h * 0.5));
    s.push_str("</g>\n");

    let get = |k: &str| sh.title.get(k).cloned().unwrap_or_default();
    let name = get("name");
    let number = get("number");
    let material = get("material");
    let author = get("author");
    let date = get("date");
    let scale = format!("1:{}", fmt_num(sh.scale_den));
    let sheet_lbl = format!("{}  单位 {}", sh.preset, d.units.symbol());

    let mut cell = |x: f64, y: f64, label: &str, value: &str| {
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}" font-family="'Microsoft YaHei',Arial,sans-serif" font-size="2.2" fill="#555555">{}</text>"##,
            n(x + 1.5),
            n(y + 3.6),
            esc(label)
        );
        let _ = writeln!(
            s,
            r##"<text x="{}" y="{}" font-family="'Microsoft YaHei',Arial,sans-serif" font-size="4.2" fill="#111111">{}</text>"##,
            n(x + 1.5),
            n(y + 9.6),
            esc(value)
        );
    };
    cell(x0, y0, "名称 TITLE", &name);
    cell(col1, y0, "图号 DWG NO", &number);
    cell(col2, y0, "材料 MATERIAL", &material);
    cell(col3, y0, "比例 SCALE", &scale);
    cell(x0, y0 + tb_h * 0.5, "图幅 / 单位", &sheet_lbl);
    cell(col1, y0 + tb_h * 0.5, "设计 DESIGNED", &author);
    cell(col2, y0 + tb_h * 0.5, "日期 DATE", &date);
    cell(col3, y0 + tb_h * 0.5, "软件", "chigui 2D");
}

/// Write the rendered SVG to disk.
pub fn write_svg(d: &Drawing, path: &std::path::Path, opts: &SvgOptions) -> std::io::Result<()> {
    std::fs::write(path, render_svg(d, opts))
}