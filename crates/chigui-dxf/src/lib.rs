//! DXF R2010 (AC1024, UTF-8) writer for chigui drawings.
//!
//! Emits a HEADER / TABLES / BLOCKS / ENTITIES / OBJECTS file with handles, layers,
//! linetypes, text & dimension styles, user blocks, native DIMENSION entities
//! (with anonymous `*D` blocks) and HATCH entities.

use chigui_core::dim::{linear_graphics, linear_measured, radial_dir, radial_graphics, radial_measured};
use chigui_core::doc::Drawing;
use chigui_core::entity::{DimKind, Entity, Geom, HAlign, RadialKind};
use chigui_core::geom::Pt;
use chigui_core::style::Color;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub struct DxfOptions {
    /// Use native DIMENSION entities (default true). When false, dimensions are baked geometry.
    pub native_dims: bool,
}

impl Default for DxfOptions {
    fn default() -> Self {
        DxfOptions { native_dims: true }
    }
}

struct W {
    out: String,
    next: u64,
}

impl W {
    fn new() -> W {
        W { out: String::with_capacity(65536), next: 0x100 }
    }
    fn handle(&mut self) -> String {
        let h = format!("{:X}", self.next);
        self.next += 1;
        h
    }
    fn g(&mut self, code: i32, val: impl AsRef<str>) {
        let _ = writeln!(self.out, "{}\n{}", code, val.as_ref());
    }
    fn gi(&mut self, code: i32, val: i64) {
        let _ = writeln!(self.out, "{}\n{}", code, val);
    }
    fn gf(&mut self, code: i32, val: f64) {
        let s = fmt_f(val);
        let _ = writeln!(self.out, "{}\n{}", code, s);
    }
    fn pt(&mut self, base: i32, p: Pt) {
        self.gf(base, p.x);
        self.gf(base + 10, p.y);
        self.gf(base + 20, 0.0);
    }
}

fn fmt_f(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let s = format!("{:.6}", v);
    let s = s.trim_end_matches('0');
    if s.ends_with('.') {
        format!("{s}0")
    } else {
        s.to_string()
    }
}

fn esc_dxf_text(s: &str) -> String {
    s.replace('\n', "\\P")
}

#[derive(Clone)]
struct DimBlockSpec {
    name: String,
    items: Vec<Entity>,
}

struct Ctx<'a> {
    d: &'a Drawing,
    native_dims: bool,
    dim_blocks: Vec<DimBlockSpec>,
    dim_index: BTreeMap<usize, usize>,
}

fn build_dim_block(d: &Drawing, e: &Entity) -> Option<DimBlockSpec> {
    let mut items: Vec<Entity> = Vec::new();
    let mk = |g: Geom, e: &Entity| -> Entity {
        let mut c = Entity::new(g);
        c.layer = e.layer.clone();
        c.color = e.color;
        c.lw = e.lw;
        c.linetype = e.linetype.clone();
        c
    };
    match &e.geom {
        Geom::LinearDim(dm) => {
            let st = d.dim_style_for(e);
            let g = linear_graphics(dm, st, d.units);
            for (a, b) in &g.lines {
                items.push(mk(Geom::Line { a: *a, b: *b }, e));
            }
            for tri in &g.arrows {
                items.push(mk(Geom::Solid { pts: tri.to_vec() }, e));
            }
            items.push(mk(
                Geom::Text {
                    text: g.text.clone(),
                    at: g.text_pos,
                    height: g.text_h,
                    rot: g.text_rot,
                    align: HAlign::Middle,
                },
                e,
            ));
        }
        Geom::RadialDim(rd) => {
            let st = d.dim_style_for(e);
            let g = radial_graphics(rd, st, d.units);
            for (a, b) in &g.lines {
                items.push(mk(Geom::Line { a: *a, b: *b }, e));
            }
            for tri in &g.arrows {
                items.push(mk(Geom::Solid { pts: tri.to_vec() }, e));
            }
            items.push(mk(
                Geom::Text {
                    text: g.text.clone(),
                    at: g.text_pos,
                    height: g.text_h,
                    rot: g.text_rot,
                    align: HAlign::Middle,
                },
                e,
            ));
        }
        _ => return None,
    }
    Some(DimBlockSpec { name: String::new(), items })
}

/// Render the drawing as a DXF R2010 ASCII string.
pub fn render_dxf(d: &Drawing, opts: &DxfOptions) -> String {
    let mut dim_blocks: Vec<DimBlockSpec> = Vec::new();
    let mut dim_of_item: BTreeMap<usize, usize> = BTreeMap::new();
    if opts.native_dims {
        for (i, it) in d.items.iter().enumerate() {
            if let Some(mut spec) = build_dim_block(d, &it.ent) {
                spec.name = format!("*D{}", dim_blocks.len() + 1);
                dim_of_item.insert(i, dim_blocks.len());
                dim_blocks.push(spec);
            }
        }
    }
    let mut ctx = Ctx {
        d,
        native_dims: opts.native_dims,
        dim_blocks,
        dim_index: dim_of_item,
    };

    let mut w = W::new();
    // Reserve the first handle for the HANDSEED placeholder (patched after everything is written).
    let handseed_placeholder = w.handle();

    w.g(0, "SECTION");
    w.g(2, "HEADER");
    w.g(9, "$ACADVER");
    w.g(1, "AC1024");
    w.g(9, "$DWGCODEPAGE");
    w.g(3, "ANSI_936");
    w.g(9, "$INSUNITS");
    w.gi(70, d.units.dxf_insunits() as i64);
    w.g(9, "$MEASUREMENT");
    w.gi(70, 1);
    let bb = d.bbox();
    let (mn, mx) = if bb.is_empty() { (Pt::new(0.0, 0.0), Pt::new(100.0, 100.0)) } else { (bb.min, bb.max) };
    w.g(9, "$EXTMIN");
    w.pt(10, mn);
    w.g(9, "$EXTMAX");
    w.pt(10, mx);
    w.g(9, "$LTSCALE");
    w.gf(40, 1.0);
    w.g(9, "$HANDSEED");
    w.g(5, &handseed_placeholder);
    w.g(0, "ENDSEC");

    w.g(0, "SECTION");
    w.g(2, "CLASSES");
    w.g(0, "ENDSEC");

    // ---- Pre-allocate block record and block begin/end handles.
    let ltype_names: Vec<String> = d.linetypes.keys().cloned().collect();
    let layers: Vec<&chigui_core::style::Layer> = d.layers.values().collect();
    let styles: Vec<&chigui_core::style::TextStyle> = d.text_styles.values().collect();
    let dimstyles: Vec<&chigui_core::style::DimStyle> = d.dim_styles.values().collect();
    let blocks: Vec<&chigui_core::doc::Block> = d.blocks.values().collect();

    let mut block_rec_handles: BTreeMap<String, String> = BTreeMap::new();
    let mut block_handles: BTreeMap<String, (String, String)> = BTreeMap::new();
    for name in ["*Model_Space", "*Paper_Space"] {
        block_rec_handles.insert(name.to_string(), w.handle());
        block_handles.insert(name.to_string(), (w.handle(), w.handle()));
    }
    for b in &blocks {
        block_rec_handles.insert(b.name.clone(), w.handle());
        block_handles.insert(b.name.clone(), (w.handle(), w.handle()));
    }
    for db in &ctx.dim_blocks {
        block_rec_handles.insert(db.name.clone(), w.handle());
        block_handles.insert(db.name.clone(), (w.handle(), w.handle()));
    }
    let model_owner = block_rec_handles["*Model_Space"].clone();

    // ---- TABLES
    w.g(0, "SECTION");
    w.g(2, "TABLES");

    // VPORT
    let tbl = table_start(&mut w, "VPORT", 1);
    emit_vport(&mut w, &tbl, (mx.y - mn.y).max(100.0) * 1.1);
    table_end(&mut w);

    // LTYPE
    let mut ltypes: Vec<(String, String, Vec<f64>)> = vec![
        ("ByBlock".into(), String::new(), vec![]),
        ("ByLayer".into(), String::new(), vec![]),
    ];
    for name in &ltype_names {
        if let Some(lt) = d.linetypes.get(name) {
            ltypes.push((name.clone(), lt.desc.clone(), lt.pattern.clone()));
        }
    }
    let tbl = table_start(&mut w, "LTYPE", ltypes.len() as i64);
    for (name, desc, pat) in &ltypes {
        let h = w.handle();
        w.g(0, "LTYPE");
        w.g(5, &h);
        w.g(330, &tbl);
        w.g(100, "AcDbSymbolTableRecord");
        w.g(100, "AcDbLinetypeTableRecord");
        w.g(2, name);
        w.gi(70, 0);
        w.g(3, if desc.is_empty() { name.as_str() } else { desc.as_str() });
        w.gi(72, 65);
        w.gi(73, pat.len() as i64);
        w.gf(40, pat.iter().map(|v| v.abs()).sum::<f64>());
        for v in pat {
            w.gf(49, *v);
            w.gi(74, 0);
        }
    }
    table_end(&mut w);

    // LAYER
    let placeholder = w.handle(); // ACDBPLACEHOLDER handle referenced by every layer (code 390)
    let tbl = table_start(&mut w, "LAYER", layers.len() as i64);
    for l in &layers {
        let h = w.handle();
        w.g(0, "LAYER");
        w.g(5, &h);
        w.g(330, &tbl);
        w.g(100, "AcDbSymbolTableRecord");
        w.g(100, "AcDbLayerTableRecord");
        w.g(2, &l.name);
        w.gi(70, if l.locked { 4 } else { 0 });
        w.gi(62, if l.visible { l.color.aci() as i64 } else { -(l.color.aci() as i64) });
        if l.color.aci() == 7 && !l.color.eq_black() && !(l.color.r == 255 && l.color.g == 255 && l.color.b == 255) {
            w.gi(420, l.color.rgb24() as i64);
        }
        w.g(6, &l.linetype);
        w.gi(370, (l.lw * 100.0).round() as i64);
        w.g(390, &placeholder);
    }
    table_end(&mut w);

    // STYLE
    let tbl = table_start(&mut w, "STYLE", styles.len() as i64);
    let mut style_handles: BTreeMap<String, String> = BTreeMap::new();
    for st in &styles {
        let h = w.handle();
        style_handles.insert(st.name.to_ascii_uppercase(), h.clone());
        w.g(0, "STYLE");
        w.g(5, &h);
        w.g(330, &tbl);
        w.g(100, "AcDbSymbolTableRecord");
        w.g(100, "AcDbTextStyleTableRecord");
        w.g(2, &st.name);
        w.gi(70, 0);
        w.gf(40, 0.0);
        w.gf(41, st.width_factor);
        w.gf(50, st.oblique);
        w.gi(71, 0);
        w.gf(42, 2.5);
        w.g(3, &st.font);
        w.g(4, "");
    }
    table_end(&mut w);

    // VIEW / UCS
    let _ = table_start(&mut w, "VIEW", 0);
    table_end(&mut w);
    let _ = table_start(&mut w, "UCS", 0);
    table_end(&mut w);

    // APPID
    let tbl = table_start(&mut w, "APPID", 1);
    let app = w.handle();
    w.g(0, "APPID");
    w.g(5, &app);
    w.g(330, &tbl);
    w.g(100, "AcDbSymbolTableRecord");
    w.g(100, "AcDbRegAppTableRecord");
    w.g(2, "ACAD");
    w.gi(70, 0);
    table_end(&mut w);

    // DIMSTYLE
    w.g(0, "TABLE");
    w.g(2, "DIMSTYLE");
    let dtbl = w.handle();
    w.g(5, &dtbl);
    w.g(330, "0");
    w.g(100, "AcDbSymbolTable");
    w.gi(70, dimstyles.len() as i64);
    w.g(100, "AcDbDimStyleTable");
    w.gi(71, dimstyles.len() as i64);
    let std_style_handle = style_handles.get("STANDARD").cloned().unwrap_or_else(|| "10".into());
    for ds in &dimstyles {
        let h = w.handle();
        w.g(0, "DIMSTYLE");
        w.g(105, &h);
        w.g(330, &dtbl);
        w.g(100, "AcDbSymbolTableRecord");
        w.g(100, "AcDbDimStyleTableRecord");
        w.g(2, &ds.name);
        w.gi(70, 0);
        w.gf(41, ds.arrow_size);
        w.gf(42, ds.ext_offset);
        w.gf(44, ds.ext_overshoot);
        w.gf(140, ds.text_h);
        w.gf(147, ds.text_gap);
        w.gf(40, 1.0);
        w.gi(73, 0);
        w.gi(74, 0);
        w.gi(77, 1);
        w.gi(271, ds.decimals as i64);
        w.g(340, &std_style_handle);
    }
    table_end(&mut w);

    // BLOCK_RECORD
    let all_block_names: Vec<String> = block_rec_handles.keys().cloned().collect();
    let tbl = table_start(&mut w, "BLOCK_RECORD", all_block_names.len() as i64);
    for name in &all_block_names {
        let rec = &block_rec_handles[name];
        w.g(0, "BLOCK_RECORD");
        w.g(5, rec);
        w.g(330, &tbl);
        w.g(100, "AcDbSymbolTableRecord");
        w.g(100, "AcDbBlockTableRecord");
        w.g(2, name);
    }
    table_end(&mut w);
    w.g(0, "ENDSEC");

    // ---- BLOCKS
    w.g(0, "SECTION");
    w.g(2, "BLOCKS");
    for name in ["*Model_Space", "*Paper_Space"] {
        emit_block_header(&mut w, name, &block_handles[name].0, &block_rec_handles[name], Pt::new(0.0, 0.0));
        emit_block_end(&mut w, &block_handles[name].1, &block_rec_handles[name]);
    }
    for b in &blocks {
        let rec = &block_rec_handles[&b.name];
        emit_block_header(&mut w, &b.name, &block_handles[&b.name].0, rec, b.base);
        for ent in &b.items {
            emit_entity(&mut ctx, &mut w, ent, rec, None);
        }
        emit_block_end(&mut w, &block_handles[&b.name].1, rec);
    }
    let dim_specs = ctx.dim_blocks.clone();
    for db in &dim_specs {
        let rec = &block_rec_handles[&db.name];
        emit_block_header(&mut w, &db.name, &block_handles[&db.name].0, rec, Pt::new(0.0, 0.0));
        for ent in &db.items {
            emit_entity(&mut ctx, &mut w, ent, rec, None);
        }
        emit_block_end(&mut w, &block_handles[&db.name].1, rec);
    }
    w.g(0, "ENDSEC");

    // ---- ENTITIES
    w.g(0, "SECTION");
    w.g(2, "ENTITIES");
    for (i, it) in d.items.iter().enumerate() {
        emit_entity(&mut ctx, &mut w, &it.ent, &model_owner, Some(i));
    }
    w.g(0, "ENDSEC");

    // ---- OBJECTS
    w.g(0, "SECTION");
    w.g(2, "OBJECTS");
    emit_objects(&mut w, &placeholder);
    w.g(0, "ENDSEC");
    w.g(0, "EOF");

    // Patch HANDSEED (first occurrence of "5\n<placeholder>\n").
    let final_seed = format!("{:X}", w.next + 16);
    let needle = format!("5\n{}\n", handseed_placeholder);
    let repl = format!("5\n{}\n", final_seed);
    w.out.replacen(&needle, &repl, 1)
}

fn table_start(w: &mut W, name: &str, count: i64) -> String {
    let tbl = w.handle();
    w.g(0, "TABLE");
    w.g(2, name);
    w.g(5, &tbl);
    w.g(330, "0");
    w.g(100, "AcDbSymbolTable");
    w.gi(70, count);
    tbl
}

fn table_end(w: &mut W) {
    w.g(0, "ENDTAB");
}

fn emit_vport(w: &mut W, tbl: &str, view_h: f64) {
    let h = w.handle();
    w.g(0, "VPORT");
    w.g(5, &h);
    w.g(330, tbl);
    w.g(100, "AcDbSymbolTableRecord");
    w.g(100, "AcDbViewportTableRecord");
    w.g(2, "*Active");
    w.gi(70, 0);
    w.gf(10, 0.0);
    w.gf(20, 0.0);
    w.gf(11, 1.0);
    w.gf(21, 1.0);
    w.gf(12, 0.0);
    w.gf(22, 0.0);
    w.gf(13, 0.0);
    w.gf(23, 0.0);
    w.gf(14, 10.0);
    w.gf(24, 10.0);
    w.gf(15, 10.0);
    w.gf(25, 10.0);
    w.gf(16, 0.0);
    w.gf(26, 0.0);
    w.gf(36, 1.0);
    w.gf(17, 0.0);
    w.gf(27, 0.0);
    w.gf(37, 0.0);
    w.gf(40, view_h);
    w.gf(41, 1.6);
    w.gf(42, 50.0);
    w.gf(43, 0.0);
    w.gf(44, 0.0);
    w.gf(50, 0.0);
    w.gf(51, 0.0);
    w.gi(71, 0);
    w.gi(72, 1000);
    w.gi(73, 1);
    w.gi(74, 3);
    w.gi(75, 0);
    w.gi(76, 0);
    w.gi(77, 0);
    w.gi(78, 0);
    w.gi(281, 0);
    w.gi(65, 1);
    w.gf(110, 0.0);
    w.gf(120, 0.0);
    w.gf(130, 0.0);
    w.gf(111, 1.0);
    w.gf(121, 0.0);
    w.gf(131, 0.0);
    w.gf(112, 0.0);
    w.gf(122, 1.0);
    w.gf(132, 0.0);
    w.gi(79, 0);
    w.gf(146, 0.0);
}

fn emit_block_header(w: &mut W, name: &str, handle: &str, rec: &str, base: Pt) {
    w.g(0, "BLOCK");
    w.g(5, handle);
    w.g(330, rec);
    w.g(100, "AcDbEntity");
    w.g(8, "0");
    w.g(100, "AcDbBlockBegin");
    w.g(2, name);
    w.gi(70, 0);
    w.gf(10, base.x);
    w.gf(20, base.y);
    w.gf(30, 0.0);
    w.g(3, name);
    w.g(1, "");
}

fn emit_block_end(w: &mut W, handle: &str, rec: &str) {
    w.g(0, "ENDBLK");
    w.g(5, handle);
    w.g(330, rec);
    w.g(100, "AcDbEntity");
    w.g(8, "0");
    w.g(100, "AcDbBlockEnd");
}

/// Writes `0 <kind>`, handle, owner, AcDbEntity common data, and returns nothing.
fn head(w: &mut W, kind: &str, e: &Entity, handle: &str, owner: &str) {
    w.g(0, kind);
    w.g(5, handle);
    w.g(330, owner);
    w.g(100, "AcDbEntity");
    w.g(8, &e.layer);
    if let Some(c) = e.color {
        w.gi(62, c.aci() as i64);
        w.gi(420, c.rgb24() as i64);
    }
    if let Some(lt) = &e.linetype {
        w.g(6, lt);
    }
    if let Some(lw) = e.lw {
        w.gi(370, (lw * 100.0).round() as i64);
    }
}

fn emit_entity(ctx: &mut Ctx, w: &mut W, e: &Entity, owner: &str, item_idx: Option<usize>) {
    match &e.geom {
        Geom::Point { at } => {
            let h = w.handle();
            head(w, "POINT", e, &h, owner);
            w.g(100, "AcDbPoint");
            w.pt(10, *at);
        }
        Geom::Line { a, b } => {
            let h = w.handle();
            head(w, "LINE", e, &h, owner);
            w.g(100, "AcDbLine");
            w.pt(10, *a);
            w.pt(11, *b);
        }
        Geom::Polyline { pts, closed } => {
            let h = w.handle();
            head(w, "LWPOLYLINE", e, &h, owner);
            w.g(100, "AcDbPolyline");
            w.gi(90, pts.len() as i64);
            w.gi(70, if *closed { 1 } else { 0 });
            for p in pts {
                w.gf(10, p.x);
                w.gf(20, p.y);
            }
        }
        Geom::Rect { at, w: rw, h: rh } => {
            let pts = [
                *at,
                Pt::new(at.x + *rw, at.y),
                Pt::new(at.x + *rw, at.y + *rh),
                Pt::new(at.x, at.y + *rh),
            ];
            let h = w.handle();
            head(w, "LWPOLYLINE", e, &h, owner);
            w.g(100, "AcDbPolyline");
            w.gi(90, 4);
            w.gi(70, 1);
            for p in &pts {
                w.gf(10, p.x);
                w.gf(20, p.y);
            }
        }
        Geom::Circle { center, r } => {
            let h = w.handle();
            head(w, "CIRCLE", e, &h, owner);
            w.g(100, "AcDbCircle");
            w.pt(10, *center);
            w.gf(40, *r);
        }
        Geom::Arc { center, r, start, end } => {
            let h = w.handle();
            head(w, "ARC", e, &h, owner);
            w.g(100, "AcDbCircle");
            w.pt(10, *center);
            w.gf(40, *r);
            w.g(100, "AcDbArc");
            w.gf(50, norm_deg(*start));
            w.gf(51, norm_deg(*end));
        }
        Geom::Solid { pts } => {
            let h = w.handle();
            head(w, "SOLID", e, &h, owner);
            w.g(100, "AcDbTrace");
            let p0 = pts.first().copied().unwrap_or(Pt::new(0.0, 0.0));
            let p1 = pts.get(1).copied().unwrap_or(p0);
            let p2 = pts.get(2).copied().unwrap_or(p1);
            let p3 = pts.get(3).copied().unwrap_or(p2);
            w.pt(10, p0);
            w.pt(11, p1);
            w.pt(12, p2);
            w.pt(13, p3);
        }
        Geom::Hatch(h) => emit_hatch(w, e, h, owner),
        Geom::Text { text, at, height, rot, align } => {
            emit_text(w, e, text, *at, *height, *rot, *align, ctx, owner);
        }
        Geom::Leader { pts, text, height } => {
            let h = w.handle();
            head(w, "LWPOLYLINE", e, &h, owner);
            w.g(100, "AcDbPolyline");
            w.gi(90, pts.len() as i64);
            w.gi(70, 0);
            for p in pts {
                w.gf(10, p.x);
                w.gf(20, p.y);
            }
            if let Some(last) = pts.last() {
                emit_text(w, e, text, Pt::new(last.x + height * 0.3, last.y + height * 0.3), *height, 0.0, HAlign::Left, ctx, owner);
            }
        }
        Geom::Insert { block, at, rot, scale } => {
            let h = w.handle();
            head(w, "INSERT", e, &h, owner);
            w.g(100, "AcDbBlockReference");
            w.g(2, block);
            w.pt(10, *at);
            w.gf(41, *scale);
            w.gf(42, *scale);
            w.gf(43, *scale);
            w.gf(50, *rot);
        }
        Geom::LinearDim(dm) => {
            if ctx.native_dims {
                if let Some(idx) = item_idx {
                    if let Some(&bi) = ctx.dim_index.get(&idx) {
                        let bname = ctx.dim_blocks[bi].name.clone();
                        let h = w.handle();
                        head(w, "DIMENSION", e, &h, owner);
                        w.g(100, "AcDbDimension");
                        w.g(2, &bname);
                        let (p2, rot_deg, dtype) = linear_def_points(dm);
                        w.pt(10, p2);
                        let st = ctx.d.dim_style_for(e);
                        let g = linear_graphics(dm, st, ctx.d.units);
                        w.pt(11, g.text_pos);
                        w.gi(70, dtype as i64);
                        w.gi(71, 5);
                        w.gf(42, linear_measured(dm));
                        if let Some(t) = &dm.text {
                            w.g(1, t);
                        }
                        w.g(3, &st.name);
                        match dm.kind {
                            DimKind::Aligned => {
                                w.g(100, "AcDbAlignedDimension");
                                w.pt(13, dm.a);
                                w.pt(14, dm.b);
                            }
                            _ => {
                                w.g(100, "AcDbAlignedDimension");
                                w.pt(13, dm.a);
                                w.pt(14, dm.b);
                                w.gf(50, rot_deg);
                                w.g(100, "AcDbRotatedDimension");
                            }
                        }
                        return;
                    }
                }
            }
            if let Some(spec) = build_dim_block(ctx.d, e) {
                for it in &spec.items {
                    emit_entity(ctx, w, it, owner, None);
                }
            }
        }
        Geom::RadialDim(rd) => {
            if ctx.native_dims {
                let mut block_name: Option<String> = None;
                if let Some(idx) = item_idx {
                    if let Some(&bi) = ctx.dim_index.get(&idx) {
                        block_name = Some(ctx.dim_blocks[bi].name.clone());
                    }
                }
                let st = ctx.d.dim_style_for(e);
                let g = radial_graphics(rd, st, ctx.d.units);
                let dir = radial_dir(rd);
                let q = rd.center.add(dir.mul(rd.r));
                let h = w.handle();
                head(w, "DIMENSION", e, &h, owner);
                w.g(100, "AcDbDimension");
                w.g(2, block_name.as_deref().unwrap_or(""));
                w.pt(10, q);
                w.pt(11, g.text_pos);
                // 128 = text placed at the user-defined location (callout shoulder in blank space).
                let callout_flag = if rd.leader.is_some() { 128 } else { 0 };
                let dtype = match rd.kind {
                    RadialKind::Diameter => 3 + 32,
                    RadialKind::Radius => 4 + 32,
                } + callout_flag;
                w.gi(70, dtype as i64);
                w.gi(71, 5);
                w.gf(42, radial_measured(rd));
                if let Some(t) = &rd.text {
                    w.g(1, t);
                }
                w.g(3, &st.name);
                match rd.kind {
                    RadialKind::Radius => {
                        w.g(100, "AcDbRadialDimension");
                        w.pt(15, rd.center);
                        w.gf(40, 0.0);
                    }
                    RadialKind::Diameter => {
                        w.g(100, "AcDbDiametricDimension");
                        let q2 = rd.center.sub(dir.mul(rd.r));
                        w.pt(15, q2);
                        w.gf(40, 0.0);
                    }
                }
                return;
            }
            if let Some(spec) = build_dim_block(ctx.d, e) {
                for it in &spec.items {
                    emit_entity(ctx, w, it, owner, None);
                }
            }
        }
    }
}

fn norm_deg(d: f64) -> f64 {
    let mut x = d % 360.0;
    if x < 0.0 {
        x += 360.0;
    }
    x
}

fn linear_def_points(dm: &chigui_core::LinearDim) -> (Pt, f64, i32) {
    let mid = Pt::new((dm.a.x + dm.b.x) * 0.5, (dm.a.y + dm.b.y) * 0.5);
    match dm.kind {
        DimKind::Horizontal => (Pt::new(dm.b.x, mid.y + dm.offset), 0.0, 32),
        DimKind::Vertical => (Pt::new(mid.x + dm.offset, dm.b.y), 90.0, 32),
        DimKind::Aligned => {
            let d = dm.b.sub(dm.a);
            let l = d.len().max(1e-12);
            let n = Pt::new(-d.y / l, d.x / l);
            (dm.b.add(n.mul(dm.offset)), 0.0, 33)
        }
        DimKind::Rotated(theta) => {
            let r = theta.to_radians();
            let n = Pt::new(-r.sin(), r.cos());
            (dm.b.add(n.mul(dm.offset)), norm_deg(theta), 32)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_text(w: &mut W, e: &Entity, text: &str, at: Pt, height: f64, rot: f64, align: HAlign, ctx: &Ctx, owner: &str) {
    let h = w.handle();
    head(w, "TEXT", e, &h, owner);
    w.g(100, "AcDbText");
    w.pt(10, at);
    w.gf(40, height);
    w.g(1, &esc_dxf_text(text));
    w.gf(50, rot);
    let style = e
        .style
        .as_deref()
        .and_then(|s| ctx.d.text_styles.get(s))
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "STANDARD".into());
    w.g(7, &style);
    let (halign, valign) = match align {
        HAlign::Left => (0, 0),
        HAlign::Center => (1, 0),
        HAlign::Right => (2, 0),
        HAlign::Middle => (1, 2),
    };
    w.gi(72, halign);
    if halign != 0 || valign != 0 {
        w.pt(11, at);
    }
    w.g(100, "AcDbText");
    w.gi(73, valign);
}

fn emit_hatch(w: &mut W, e: &Entity, h: &chigui_core::entity::Hatch, owner: &str) {
    let handle = w.handle();
    w.g(0, "HATCH");
    w.g(5, &handle);
    w.g(330, owner);
    w.g(100, "AcDbEntity");
    w.g(8, &e.layer);
    if let Some(c) = e.color {
        w.gi(62, c.aci() as i64);
        w.gi(420, c.rgb24() as i64);
    }
    w.g(100, "AcDbHatch");
    w.gf(10, 0.0);
    w.gf(20, 0.0);
    w.gf(30, 0.0);
    w.gf(210, 0.0);
    w.gf(220, 0.0);
    w.gf(230, 1.0);
    let pat_name = if h.solid {
        "SOLID".to_string()
    } else {
        let p = h.pattern.trim().to_ascii_uppercase();
        if p.is_empty() { "ANSI31".into() } else { p }
    };
    w.g(2, &pat_name);
    w.gi(70, if h.solid { 1 } else { 0 });
    w.gi(71, 0);
    w.gi(91, h.loops.len() as i64);
    for (i, lp) in h.loops.iter().enumerate() {
        let flags = if i == 0 { 3 } else { 2 };
        w.gi(92, flags);
        w.gi(72, 0);
        w.gi(73, 1);
        w.gi(93, lp.len() as i64);
        for p in lp {
            w.gf(10, p.x);
            w.gf(20, p.y);
        }
        w.gi(97, 0);
    }
    w.gi(75, 0);
    w.gi(76, 1);
    if h.solid {
        w.gi(98, 0);
    } else {
        w.gf(52, h.angle);
        w.gf(41, h.scale);
        w.gi(77, 0);
        let cross = pat_name == "ANSI37" || pat_name == "CROSS";
        w.gi(78, if cross { 2 } else { 1 });
        let spacing = 3.0 * h.scale.max(1e-3);
        let angles: Vec<f64> = if cross { vec![h.angle, 90.0 + h.angle] } else { vec![45.0 + h.angle] };
        for ang in angles {
            let a = ang.to_radians();
            w.gf(53, ang);
            w.gf(43, 0.0);
            w.gf(44, 0.0);
            w.gf(45, -a.sin() * spacing);
            w.gf(46, a.cos() * spacing);
            w.gi(79, 0);
        }
        w.gi(98, 0);
    }
}

fn emit_objects(w: &mut W, placeholder: &str) {
    let root = w.handle();
    let dict_plot = w.handle();
    let dict_group = w.handle();
    let dict_mlinestyle = w.handle();
    w.g(0, "DICTIONARY");
    w.g(5, &root);
    w.g(330, "0");
    w.g(100, "AcDbDictionary");
    w.gi(281, 1);
    w.g(3, "ACAD_GROUP");
    w.g(350, &dict_group);
    w.g(3, "ACAD_MLINESTYLE");
    w.g(350, &dict_mlinestyle);
    w.g(3, "ACAD_PLOTSTYLENAME");
    w.g(350, &dict_plot);

    w.g(0, "DICTIONARY");
    w.g(5, &dict_group);
    w.g(330, &root);
    w.g(100, "AcDbDictionary");
    w.gi(281, 1);

    w.g(0, "DICTIONARY");
    w.g(5, &dict_mlinestyle);
    w.g(330, &root);
    w.g(100, "AcDbDictionary");
    w.gi(281, 1);
    let mls = w.handle();
    w.g(3, "Standard");
    w.g(350, &mls);
    w.g(0, "MLINESTYLE");
    w.g(5, &mls);
    w.g(330, &dict_mlinestyle);
    w.g(100, "AcDbMlineStyle");
    w.g(2, "Standard");
    w.gi(70, 0);
    w.gi(71, 0);
    w.gf(49, 0.5);
    w.gi(62, 256);
    w.gi(6, 0);

    w.g(0, "ACDBDICTIONARYWDFLT");
    w.g(5, &dict_plot);
    w.g(330, &root);
    w.g(100, "AcDbDictionary");
    w.gi(281, 1);
    w.g(3, "Normal");
    w.g(350, placeholder);
    w.g(100, "AcDbDictionaryWithDefault");
    w.g(340, placeholder);

    w.g(0, "ACDBPLACEHOLDER");
    w.g(5, placeholder);
    w.g(330, &dict_plot);
}

/// Write the DXF to disk.
pub fn write_dxf(d: &Drawing, path: &std::path::Path, opts: &DxfOptions) -> std::io::Result<()> {
    std::fs::write(path, render_dxf(d, opts))
}

#[allow(dead_code)]
fn _colors(_: &Color) {}