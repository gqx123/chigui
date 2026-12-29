//! chigui — deterministic 2D precise-dimension drawing CLI.

use chigui_bridge::project::ViewKind;
use chigui_bridge::{project_file, ScultaOptions};
use chigui_core::doc::{Sheet, Session};
use chigui_core::geom::fmt_num;
use chigui_core::queries::{geom_area, geom_length};
use chigui_core::{
    Color, Drawing, Geom, Layer, Unit,
};
use chigui_dxf::{write_dxf, DxfOptions};
use chigui_lang::{run_file, run_script_with, RunResult};
use chigui_svg::{sheet_fit_warning, write_svg, SvgOptions};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const SPEC_JSON: &str = r#"{
  "name": "chigui",
  "version": "1.0.0",
  "summary": "Deterministic 2D precise-dimension drawing engine: script in, strict validation, rollback on failure, DXF R2010 (UTF-8, mm) and SVG out.",
  "units": {"default": "mm", "supported": ["mm", "cm", "m", "in", "ft"]},
  "coordinates": "Cartesian, values stored in millimetres, angles in degrees, CCW positive",
  "statements": [
    "units mm|cm|m|in|ft",
    "let NAME = expr",
    "layer NAME [color=#rrggbb|name] [lw=0.25] [lt=CONTINUOUS|DASHED|HIDDEN|CENTER|PHANTOM] [visible=true] [locked=false]",
    "dimstyle [NAME] [text_h=3.5] [arrow=2.5] [ext_offset=1.0] [ext_overshoot=1.5] [text_gap=0.8] [decimals=3] [prefix=] [suffix=]",
    "textstyle [NAME] [font=] [width=0.75] [oblique=0]",
    "sheet A0..A4 [scale=N] [landscape=true|portrait=true] [margin=10] [name=] [number=] [material=] [author=] [date=]",
    "block NAME [base=(x,y)] { ... }",
    "move dx dy [item=NAME] | rotate deg [about=(x,y)] [item=NAME] | scale k [about=(x,y)] [item=NAME] | mirror x|y [item=NAME]",
    "erase NAME|all",
    "checkpoint NAME | rollback NAME | undo",
    "assert eq|area|length|bbox|count|layer|valid ...",
    "project \"input.sculta|.glb|.stl|.obj\" [views=\"front,top,right\"] [sections=\"0,10\"] [bbox_dims=true] [circle_dims=true] [layer_prefix=VIEW] [target=(x,y)] [hatch=ANSI31|none] [labels=true] [label_scale=50] [spacing=0] [feature_deg=12] [bin=path]",
    "echo ...",
    "NAME = primitive ...   (named item, replaced on re-assignment)"
  ],
  "primitives": {
    "point (x,y)": "point",
    "line (x1,y1) (x2,y2)": "line segment",
    "poly (x,y) ... [closed=true]": "polyline",
    "rect (x,y) w h": "rectangle",
    "circle (cx,cy) r": "circle",
    "arc (cx,cy) r start end": "circular arc, degrees CCW",
    "solid (x,y) (x,y) (x,y) ...": "filled polygon",
    "hatch [\"ANSI31\"] [[(x,y),...]] [holes=[[...]]] [scale=1] [angle=0] [solid=false]": "associative hatch with optional holes",
    "text \"str\" [at=(x,y)] [height=3.5] [rot=0] [align=left|center|middle|right] [style=CJK]": "single-line text",
    "dim_h|dim_v|dim_al (x1,y1) (x2,y2) [offset] [offset=-10] [text=] [expect=] [style=]": "linear / aligned dimension",
    "dim_rot (x1,y1) (x2,y2) angle=deg [offset=] [expect=]": "rotated linear dimension",
    "dim_dia|dim_rad (cx,cy) r [angle=45] [text=] [expect=] [elbow=(x,y)] [style=]": "diameter / radius dimension (mechanical drawing): diameter draws a through-centre dimension line kept off horizontal/vertical, with two OUTSIDE arrowheads pointing inward at the circumference, a short tail past each arrow base, radial run-out to elbow, horizontal shoulder and text on the shoulder line; radius uses a single-arrow leader with the same shoulder; elbow=(x,y) sets the elbow, otherwise it is placed automatically outside the circle",
    "leader \"text\" (x0,y0) (x1,y1) ... [height=3.5]": "leader / callout",
    "insert BLOCK (x,y)|at=(x,y) [rot=0] [scale=1]": "block insert",
    "common attrs": "layer=NAME lt=LINETYPE color=#rrggbb lw=mm style=NAME expect=NUMBER"
  },
  "queries": ["len(NAME)", "area(NAME)", "bbox_w(NAME)", "bbox_h(NAME)", "dist((x,y),(x,y))", "count()", "abs(x)", "sqrt(x)", "min(a,b)", "max(a,b)"],
  "assertions": [
    "assert eq EXPR EXPR [tol=1e-6]",
    "assert area NAME EXPR [tol=]",
    "assert length NAME EXPR [tol=]",
    "assert bbox NAME (minx,miny) (maxx,maxy) [tol=]",
    "assert count N",
    "assert layer NAME",
    "assert valid"
  ],
  "limits": {
    "script_bytes": 2097152,
    "items": 200000,
    "polyline_points": 20000,
    "name_length": 128,
    "text_chars": 256,
    "hatch_loops": 256
  },
  "diagnostics": [
    "lex", "parse", "type_error", "arg", "limit", "unknown_statement", "unknown_identifier", "unknown_function",
    "unknown_item", "unknown_option", "bad_color", "division_by_zero", "unsupported", "undo", "rollback", "assert",
    "undefined_layer", "undefined_linetype", "undefined_block", "degenerate_geometry", "non_finite",
    "dim_mismatch", "invalid_text", "bridge", "io"
  ],
  "exit_codes": {"0": "ok", "1": "syntax/eval/io", "2": "usage/argument", "3": "strict invariant or assert failure (nothing written)"}
}"#;

// ---------------------------------------------------------------------------
// Argument helpers
// ---------------------------------------------------------------------------

struct Args {
    pos: Vec<String>,
    kv: Vec<(String, Option<String>)>,
}

fn parse_args(argv: &[String]) -> Args {
    let mut pos = Vec::new();
    let mut kv: Vec<(String, Option<String>)> = Vec::new();
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a == "-o" {
            if i + 1 < argv.len() {
                kv.push(("out".into(), Some(argv[i + 1].clone())));
                i += 2;
                continue;
            }
        }
        if a == "-v" || a == "-V" {
            kv.push(("version".into(), None));
            i += 1;
            continue;
        }
        if a == "-h" {
            kv.push(("help".into(), None));
            i += 1;
            continue;
        }
        if let Some(rest) = a.strip_prefix("--") {
            if let Some(eq) = rest.find('=') {
                kv.push((rest[..eq].to_ascii_lowercase(), Some(rest[eq + 1..].to_string())));
                i += 1;
            } else if i + 1 < argv.len() && !argv[i + 1].starts_with("--") {
                kv.push((rest.to_ascii_lowercase(), Some(argv[i + 1].clone())));
                i += 2;
            } else {
                kv.push((rest.to_ascii_lowercase(), None));
                i += 1;
            }
        } else {
            pos.push(a.clone());
            i += 1;
        }
    }
    Args { pos, kv }
}

impl Args {
    fn opt(&self, key: &str) -> Option<&str> {
        self.kv.iter().rev().find(|(k, _)| k == key).and_then(|(_, v)| v.as_deref())
    }
    fn has(&self, key: &str) -> bool {
        self.kv.iter().any(|(k, _)| k == key)
    }
}

// ---------------------------------------------------------------------------
// JSON helpers (no serde derive needed; output is small and deterministic)
// ---------------------------------------------------------------------------

fn jesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn geom_type(g: &Geom) -> &'static str {
    match g {
        Geom::Point { .. } => "point",
        Geom::Line { .. } => "line",
        Geom::Polyline { .. } => "polyline",
        Geom::Rect { .. } => "rect",
        Geom::Circle { .. } => "circle",
        Geom::Arc { .. } => "arc",
        Geom::Solid { .. } => "solid",
        Geom::Hatch(_) => "hatch",
        Geom::Text { .. } => "text",
        Geom::LinearDim(_) => "dim_linear",
        Geom::RadialDim(_) => "dim_radial",
        Geom::Leader { .. } => "leader",
        Geom::Insert { .. } => "insert",
    }
}

fn summary_json(d: &Drawing, warnings: &[String], observations: &[String]) -> String {
    let mut s = String::new();
    let bb = d.bbox();
    s.push('{');
    s.push_str(&format!("\"valid\":true,\"units\":\"{}\",", d.units.symbol()));
    if bb.is_empty() {
        s.push_str("\"bbox\":null,");
    } else {
        s.push_str(&format!(
            "\"bbox\":{{\"min\":[{},{}],\"max\":[{},{}],\"width\":{},\"height\":{}}},",
            fmt_num(bb.min.x),
            fmt_num(bb.min.y),
            fmt_num(bb.max.x),
            fmt_num(bb.max.y),
            fmt_num(bb.width()),
            fmt_num(bb.height())
        ));
    }
    s.push_str(&format!("\"count\":{},", d.items.len()));
    s.push_str("\"items\":[");
    for (i, it) in d.items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        let area = geom_area(&it.ent.geom).unwrap_or(0.0);
        s.push_str(&format!(
            "{{\"name\":\"{}\",\"type\":\"{}\",\"layer\":\"{}\",\"length\":{},\"area\":{}}}",
            jesc(&it.name),
            geom_type(&it.ent.geom),
            jesc(&it.ent.layer),
            fmt_num(geom_length(&it.ent.geom)),
            fmt_num(area)
        ));
    }
    s.push_str("],\"layers\":[");
    for (i, (name, l)) in d.layers.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"name\":\"{}\",\"color\":\"{}\",\"linetype\":\"{}\",\"lw\":{}}}",
            jesc(name),
            l.color.hex(),
            jesc(&l.linetype),
            fmt_num(l.lw)
        ));
    }
    s.push_str("],\"sheets\":[");
    for (i, sh) in d.sheets.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!(
            "{{\"preset\":\"{}\",\"width\":{},\"height\":{},\"scale\":\"1:{}\"}}",
            jesc(&sh.preset),
            fmt_num(sh.width),
            fmt_num(sh.height),
            fmt_num(sh.scale_den)
        ));
    }
    s.push_str("],\"warnings\":[");
    for (i, w) in warnings.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{}\"", jesc(w)));
    }
    s.push_str("],\"observations\":[");
    for (i, o) in observations.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        s.push_str(&format!("\"{}\"", jesc(o)));
    }
    s.push_str("]}");
    s
}

// ---------------------------------------------------------------------------
// Writers
// ---------------------------------------------------------------------------

fn write_dxf_file(d: &Drawing, path: &str, native_dims: bool) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
    }
    write_dxf(d, Path::new(path), &DxfOptions { native_dims }).map_err(|e| format!("write {path}: {e}"))
}

fn write_svg_file(d: &Drawing, path: &str) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
    }
    write_svg(d, Path::new(path), &SvgOptions::default()).map_err(|e| format!("write {path}: {e}"))
}

fn write_json_file(d: &Drawing, path: &str, warnings: &[String], obs: &[String]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("create dir {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, summary_json(d, warnings, obs) + "\n").map_err(|e| format!("write {path}: {e}"))
}

fn emit_script_outputs(
    res: &RunResult,
    out: Option<&str>,
    dxf: Option<&str>,
    svg: Option<&str>,
    json: Option<&str>,
    native_dims: bool,
) -> Result<Vec<String>, String> {
    let d = res.session.drawing.as_ref();
    let mut dxf_paths: Vec<String> = Vec::new();
    let mut svg_paths: Vec<String> = Vec::new();
    let mut json_paths: Vec<String> = Vec::new();
    if let Some(o) = out {
        let low = o.to_ascii_lowercase();
        if low.ends_with(".dxf") {
            dxf_paths.push(o.to_string());
        } else if low.ends_with(".svg") {
            svg_paths.push(o.to_string());
        } else if low.ends_with(".json") {
            json_paths.push(o.to_string());
        } else {
            return Err(format!("cannot infer output format from '{o}' (use .dxf, .svg or .json)"));
        }
    }
    if let Some(x) = dxf {
        dxf_paths.push(x.to_string());
    }
    if let Some(x) = svg {
        svg_paths.push(x.to_string());
    }
    if let Some(x) = json {
        json_paths.push(x.to_string());
    }
    let mut made = Vec::new();
    for p in &dxf_paths {
        write_dxf_file(d, p, native_dims)?;
        made.push(format!("dxf: {p}"));
    }
    for p in &svg_paths {
        write_svg_file(d, p)?;
        made.push(format!("svg: {p}"));
    }
    for p in &json_paths {
        write_json_file(d, p, &res.warnings, &res.observations)?;
        made.push(format!("json: {p}"));
    }
    Ok(made)
}

fn print_warnings(res: &RunResult) {
    for w in &res.warnings {
        eprintln!("warning: {w}");
    }
    if let Some(d) = res.session.drawing.sheets.last() {
        if let Some(w) = sheet_fit_warning(res.session.drawing.as_ref()) {
            let _ = d;
            eprintln!("warning: {w}");
        }
    }
}

// ---------------------------------------------------------------------------
// eval / check / spec
// ---------------------------------------------------------------------------

/// Exit codes: 0 ok · 1 syntax/eval/IO · 2 usage/argument · 3 strict invariant/assert failure.
fn diag_exit_code(code: &str) -> i32 {
    match code {
        "assert" | "dim_mismatch" | "degenerate_geometry" | "non_finite" | "undefined_layer"
        | "undefined_linetype" | "undefined_block" | "invalid_text" => 3,
        _ => 1,
    }
}

fn cmd_eval(args: &Args) -> Result<i32, String> {
    let file = args.pos.first().ok_or("usage: chigui eval <script.chigui> [--out FILE] [--dxf FILE] [--svg FILE] [--json FILE]")?;
    let res = match run_file(Path::new(file)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return Ok(diag_exit_code(&e.code));
        }
    };
    let native_dims = !args.has("no-native-dims");
    let made = emit_script_outputs(
        &res,
        args.opt("out"),
        args.opt("dxf"),
        args.opt("svg"),
        args.opt("json"),
        native_dims,
    )?;
    print_warnings(&res);
    let d = res.session.drawing.as_ref();
    if args.has("json") || args.opt("out").map(|o| o.ends_with(".json")).unwrap_or(false) {
        // JSON already written; stdout stays quiet for scripts.
    } else if args.has("quiet") {
    } else {
        let bb = d.bbox();
        let dims = if bb.is_empty() {
            "empty".to_string()
        } else {
            format!("{} x {} mm", fmt_num(bb.width()), fmt_num(bb.height()))
        };
        println!(
            "ok: {} item(s), {} layer(s), extent {}",
            d.items.len(),
            d.layers.len(),
            dims
        );
    }
    for m in made {
        println!("wrote {m}");
    }
    Ok(0)
}

fn cmd_check(args: &Args) -> Result<i32, String> {
    let file = args.pos.first().ok_or("usage: chigui check <script.chigui> [--out FILE.json]")?;
    let res = match run_file(Path::new(file)) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return Ok(diag_exit_code(&e.code));
        }
    };
    for w in &res.warnings {
        println!("warning: {w}");
    }
    if let Some(o) = args.opt("out") {
        write_json_file(res.session.drawing.as_ref(), o, &res.warnings, &res.observations)?;
        println!("wrote json: {o}");
    } else if args.has("json") {
        println!("{}", summary_json(res.session.drawing.as_ref(), &res.warnings, &res.observations));
    } else {
        println!(
            "OK: {} item(s), {} warning(s)",
            res.session.drawing.items.len(),
            res.warnings.len()
        );
    }
    Ok(0)
}


// ---------------------------------------------------------------------------
// sculta / project
// ---------------------------------------------------------------------------

fn build_sculta_drawing(input: &str, args: &Args) -> Result<Drawing, String> {
    let sheet_preset = args.opt("sheet").map(|s| s.to_string());
    let explicit_scale: Option<f64> = args
        .opt("sheet-scale")
        .map(|s| s.parse::<f64>().map_err(|_| "invalid --sheet-scale".to_string()))
        .transpose()?;
    if sheet_preset.is_some() && explicit_scale.is_none() {
        // Automatic sheet scale: try ISO preferred scale denominators until the
        // projected drawing (with its labels) fits the title-block drawing area.
        let mut last = None;
        for den in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0] {
            let d = build_sculta_drawing_scaled(input, args, sheet_preset.as_deref(), den)?;
            if sheet_fit_warning(&d).is_none() {
                return Ok(d);
            }
            last = Some(d);
        }
        return Ok(last.expect("at least one scale tried"));
    }
    build_sculta_drawing_scaled(input, args, sheet_preset.as_deref(), explicit_scale.unwrap_or(1.0))
}

fn build_sculta_drawing_scaled(
    input: &str,
    args: &Args,
    sheet_preset: Option<&str>,
    scale_den: f64,
) -> Result<Drawing, String> {
    let mut o = ScultaOptions::default();
    let mut views_set = false;
    if let Some(v) = args.opt("views").or_else(|| args.opt("view")) {
        views_set = true;
        for w in v.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
            if w.is_empty() {
                continue;
            }
            let vk = ViewKind::parse(w)
                .ok_or_else(|| format!("unknown view '{w}' (front/back/left/right/top/bottom)"))?;
            o.views.push(vk);
        }
    }
    if let Some(s) = args.opt("sections").or_else(|| args.opt("section")) {
        for w in s.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
            if w.is_empty() {
                continue;
            }
            let z: f64 = w.parse().map_err(|_| format!("invalid section z '{w}'"))?;
            o.sections.push(z);
        }
    }
    if !views_set && o.sections.is_empty() {
        o.views = vec![ViewKind::Front, ViewKind::Top, ViewKind::Right];
    }
    if args.has("bbox-dims") || args.has("dims") {
        o.auto_dim_bbox = true;
    }
    if args.has("circle-dims") {
        o.auto_dim_circles = true;
    }
    if let Some(p) = args.opt("prefix") {
        o.layer_prefix = p.to_string();
    }
    if let Some(s) = args.opt("spacing") {
        o.spacing = s.parse().map_err(|_| "invalid --spacing".to_string())?;
    }
    if args.has("no-labels") {
        o.labels = false;
    }
    if args.has("solid") {
        o.hatch = Some("SOLID".into());
    }
    if let Some(h) = args.opt("hatch") {
        o.hatch = if h.eq_ignore_ascii_case("none") { None } else { Some(h.to_string()) };
    }
    if let Some(b) = args.opt("bin") {
        o.sculta_bin = Some(b.to_string());
    }
    let mut d = Drawing::new(Unit::Mm);
    if let Some(preset) = sheet_preset {
        o.label_scale = scale_den;
        let mut title: BTreeMap<String, String> = BTreeMap::new();
        for k in ["name", "number", "material", "author", "date"] {
            title.insert(k.into(), String::new());
        }
        if let Some(t) = args.opt("title") {
            for pair in t.split(',') {
                if let Some(eq) = pair.find('=') {
                    let k = pair[..eq].trim().to_string();
                    let v = pair[eq + 1..].trim().to_string();
                    title.insert(k, v);
                }
            }
        }
        let mut sh = Sheet::new(preset, true, scale_den, title.clone()).map_err(|e| e.to_string())?;
        sh.title.insert("scale".into(), format!("1:{}", fmt_num(scale_den)));
        d.sheets.push(sh);
    }
    let p = Path::new(input);
    let ents = project_file(p, &o)?;
    for e in ents {
        if !d.layers.contains_key(&e.layer) {
            let mut l = Layer::new(&e.layer);
            let up = e.layer.to_ascii_uppercase();
            if up == o.dim_layer.to_ascii_uppercase() {
                l.color = Color::new(20, 90, 170);
            } else if up == o.hatch_layer.to_ascii_uppercase() {
                l.color = Color::new(110, 110, 110);
                l.lw = 0.13;
            } else if up == o.text_layer.to_ascii_uppercase() || up.contains("LABEL") {
                l.color = Color::new(0, 0, 0);
            }
            d.define_layer(l);
        }
        d.add_item(None, e).map_err(|e| e.to_string())?;
    }
    // Auto-scale dimension styling: with a sheet, DIMSCALE = sheet scale denominator
    // (so 3.5 mm paper text stays 3.5 mm on paper); without a sheet, scale to the drawing extent.
    let sheet_scale = d.sheets.last().map(|s| s.scale_den);
    let bb = d.bbox();
    let extent = bb.width().max(bb.height()).max(1.0);
    let k = sheet_scale.unwrap_or_else(|| (extent / 350.0).max(1.0));
    if let Some(st) = d.dim_styles.get_mut("STANDARD") {
        st.text_h = 3.5 * k;
        st.arrow_size = 2.5 * k;
        st.ext_offset = 1.0 * k;
        st.ext_overshoot = 1.5 * k;
        st.text_gap = 0.8 * k;
    }
    Ok(d)
}

fn cmd_sculta(args: &Args) -> Result<i32, String> {
    let input = args
        .pos
        .first()
        .ok_or("usage: chigui sculta <input.sculta|glb|stl|obj> [--views front,top,right] [--sections 0,10] [--bbox-dims] [--circle-dims] [--out FILE] [--dxf FILE] [--svg FILE]")?;
    let d = match build_sculta_drawing(input, args) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {e}");
            return Ok(1);
        }
    };
    let native_dims = !args.has("no-native-dims");
    let mut made: Vec<String> = Vec::new();
    let mut dxf_paths: Vec<String> = Vec::new();
    let mut svg_paths: Vec<String> = Vec::new();
    if let Some(o) = args.opt("out") {
        let low = o.to_ascii_lowercase();
        if low.ends_with(".dxf") {
            dxf_paths.push(o.to_string());
        } else if low.ends_with(".svg") {
            svg_paths.push(o.to_string());
        } else {
            return Err(format!("cannot infer output format from '{o}' (use .dxf or .svg)"));
        }
    }
    if let Some(x) = args.opt("dxf") {
        dxf_paths.push(x.to_string());
    }
    if let Some(x) = args.opt("svg") {
        svg_paths.push(x.to_string());
    }
    if dxf_paths.is_empty() && svg_paths.is_empty() {
        dxf_paths.push("out.dxf".to_string());
    }
    for p in &dxf_paths {
        write_dxf_file(&d, p, native_dims)?;
        made.push(format!("dxf: {p}"));
    }
    for p in &svg_paths {
        write_svg_file(&d, p)?;
        made.push(format!("svg: {p}"));
    }
    if let Some(j) = args.opt("json") {
        write_json_file(&d, j, &[], &[])?;
        made.push(format!("json: {j}"));
    }
    if let Some(w) = sheet_fit_warning(&d) {
        eprintln!("warning: {w}");
    }
    let bb = d.bbox();
    println!(
        "ok: {} item(s), {} layer(s), extent {} x {} mm",
        d.items.len(),
        d.layers.len(),
        fmt_num(bb.width()),
        fmt_num(bb.height())
    );
    for m in made {
        println!("wrote {m}");
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// MCP server (stdlib JSON-RPC 2.0 over newline-delimited stdio)
// ---------------------------------------------------------------------------

fn mcp_tools() -> serde_json::Value {
    serde_json::json!([
        {
            "name": "chigui_eval",
            "description": "Run a Chigui-Pipe script (source text or file path) with strict validation and rollback. Returns JSON observations or exports SVG/DXF.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": {"type": "string", "description": "Chigui-Pipe source text"},
                    "file": {"type": "string", "description": "Path to a .chigui script (alternative to script)"},
                    "format": {"type": "string", "enum": ["json", "svg", "dxf"], "description": "Return this representation as text (default json)"},
                    "out": {"type": "string", "description": "Optional file path to write the selected representation"}
                }
            }
        },
        {
            "name": "chigui_inspect",
            "description": "Run a script (text or file) and return the JSON observation summary: bbox, item list, layers, warnings, lints.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": {"type": "string"},
                    "file": {"type": "string"}
                }
            }
        },
        {
            "name": "chigui_export",
            "description": "Export a .chigui script file to SVG or DXF R2010.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": {"type": "string"},
                    "format": {"type": "string", "enum": ["svg", "dxf"]},
                    "out": {"type": "string"}
                },
                "required": ["file", "format", "out"]
            }
        },
        {
            "name": "chigui_tx",
            "description": "Apply a list of Chigui-Pipe operations to a script file (e.g. ['erase D1','line (0,0) (10,10)']), with validation and rollback on failure. Returns the JSON summary and the new script text.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "file": {"type": "string"},
                    "ops": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["file", "ops"]
            }
        },
        {
            "name": "chigui_sculta",
            "description": "Project a .sculta/.glb/.stl/.obj 3D file into 2D views/sections and return JSON summary or export SVG/DXF.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "input": {"type": "string"},
                    "views": {"type": "string", "description": "comma separated: front,top,right,left,back,bottom"},
                    "sections": {"type": "string", "description": "comma separated Z values"},
                    "bbox_dims": {"type": "boolean"},
                    "circle_dims": {"type": "boolean"},
                    "format": {"type": "string", "enum": ["json", "svg", "dxf"]},
                    "out": {"type": "string"}
                },
                "required": ["input"]
            }
        }
    ])
}

/// Resolve a path to an absolute path for confinement checks. For files that do
/// not exist yet, the nearest existing ancestor is canonicalized and the
/// remaining components are appended lexically (so `..` is resolved correctly).
fn canonical_for_check(p: &Path) -> Option<PathBuf> {
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(p)
    };
    if let Ok(c) = std::fs::canonicalize(&abs) {
        return Some(c);
    }
    let mut cur: &Path = &abs;
    let mut tail: Vec<OsString> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(cur) {
            let mut out = c;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return Some(out);
        }
        let name = cur.file_name()?.to_os_string();
        tail.push(name);
        cur = cur.parent()?;
    }
}

/// Apply `--root DIR` workspace confinement to a path read or written through MCP.
/// Without roots the path is returned untouched (legacy cwd-relative behavior).
/// With roots, relative paths resolve against the first root and the final
/// canonical location must lie inside at least one root.
fn confined_path(s: &str, roots: &[PathBuf]) -> Result<PathBuf, String> {
    if roots.is_empty() {
        return Ok(PathBuf::from(s));
    }
    let p = Path::new(s);
    let abs = if p.is_absolute() {
        p.to_path_buf()
    } else {
        roots[0].join(p)
    };
    let canon = canonical_for_check(&abs)
        .ok_or_else(|| format!("cannot resolve path '{s}'"))?;
    if roots.iter().any(|r| canon.starts_with(r)) {
        Ok(abs)
    } else {
        Err(format!(
            "path '{s}' is outside the allowed --root workspace"
        ))
    }
}

fn run_script_text(
    script: &str,
    file: Option<&str>,
    roots: &[PathBuf],
) -> Result<RunResult, String> {
    match file {
        Some(f) => {
            let p = confined_path(f, roots)?;
            run_file(&p).map_err(|e| e.to_string())
        }
        None => {
            let base = roots.first().map(|p| p.as_path());
            run_script_with(script, base, Session::new(Unit::Mm)).map_err(|e| e.to_string())
        }
    }
}

fn mcp_call_tool(name: &str, a: &serde_json::Value, roots: &[PathBuf]) -> Result<String, String> {
    let get_str = |k: &str| a.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
    match name {
        "chigui_eval" | "chigui_inspect" => {
            let script = get_str("script").unwrap_or_default();
            let file = get_str("file");
            let res = run_script_text(&script, file.as_deref(), roots)?;
            let fmt = get_str("format").unwrap_or_else(|| "json".into());
            let out = get_str("out");
            let out_path = match &out {
                Some(o) => Some(confined_path(o, roots)?),
                None => None,
            };
            let d = res.session.drawing.as_ref();
            let text = match fmt.as_str() {
                "svg" => {
                    let s = chigui_svg::render_svg(d, &SvgOptions::default());
                    if let Some(o) = &out_path {
                        write_svg_file(d, &o.to_string_lossy())?;
                    }
                    s
                }
                "dxf" => {
                    let s = chigui_dxf::render_dxf(d, &DxfOptions::default());
                    if let Some(o) = &out_path {
                        write_dxf_file(d, &o.to_string_lossy(), true)?;
                    }
                    s
                }
                _ => {
                    let s = summary_json(d, &res.warnings, &res.observations);
                    if let Some(o) = &out_path {
                        write_json_file(d, &o.to_string_lossy(), &res.warnings, &res.observations)?;
                    }
                    s
                }
            };
            Ok(text)
        }
        "chigui_export" => {
            let file = get_str("file").ok_or("missing 'file'")?;
            let fmt = get_str("format").ok_or("missing 'format'")?;
            let out = get_str("out").ok_or("missing 'out'")?;
            let in_path = confined_path(&file, roots)?;
            let out_path = confined_path(&out, roots)?;
            let res = run_file(&in_path).map_err(|e| e.to_string())?;
            let d = res.session.drawing.as_ref();
            match fmt.as_str() {
                "svg" => write_svg_file(d, &out_path.to_string_lossy())?,
                "dxf" => write_dxf_file(d, &out_path.to_string_lossy(), true)?,
                other => return Err(format!("unsupported format '{other}'")),
            }
            Ok(format!("wrote {fmt}: {out}"))
        }
        "chigui_tx" => {
            let file = get_str("file").ok_or("missing 'file'")?;
            let in_path = confined_path(&file, roots)?;
            let ops: Vec<String> = a
                .get("ops")
                .and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                .ok_or("missing 'ops' array of strings")?;
            let base = std::fs::read_to_string(&in_path)
                .map_err(|e| format!("read {}: {e}", in_path.display()))?;
            let mut script = base.clone();
            script.push('\n');
            for op in &ops {
                script.push_str(op);
                script.push('\n');
            }
            let base_dir = in_path.parent();
            let res = run_script_with(&script, base_dir, Session::new(Unit::Mm)).map_err(|e| e.to_string())?;
            let d = res.session.drawing.as_ref();
            let summary = summary_json(d, &res.warnings, &res.observations);
            let mut out_obj: serde_json::Value = serde_json::from_str(&summary).map_err(|e| e.to_string())?;
            out_obj["script"] = serde_json::Value::String(script);
            Ok(out_obj.to_string())
        }
        "chigui_sculta" => {
            let raw_input = get_str("input").ok_or("missing 'input'")?;
            let input = confined_path(&raw_input, roots)?;
            let input = input.to_string_lossy().to_string();
            let fmt = get_str("format").unwrap_or_else(|| "json".into());
            let out_path = match get_str("out") {
                Some(o) => Some(confined_path(&o, roots)?),
                None => None,
            };
            let mut args = Args {
                pos: vec![input],
                kv: Vec::new(),
            };
            for (k, v) in [
                ("views", get_str("views")),
                ("sections", get_str("sections")),
                ("format", Some(fmt.clone())),
            ] {
                if let Some(v) = v {
                    args.kv.push((k.to_string(), Some(v)));
                }
            }
            if a.get("bbox_dims").and_then(|v| v.as_bool()).unwrap_or(false) {
                args.kv.push(("bbox-dims".into(), None));
            }
            if a.get("circle_dims").and_then(|v| v.as_bool()).unwrap_or(false) {
                args.kv.push(("circle-dims".into(), None));
            }
            let d = build_sculta_drawing(&args.pos[0], &args)?;
            let text = match fmt.as_str() {
                "svg" => {
                    let s = chigui_svg::render_svg(&d, &SvgOptions::default());
                    if let Some(o) = &out_path {
                        write_svg_file(&d, &o.to_string_lossy())?;
                    }
                    s
                }
                "dxf" => {
                    let s = chigui_dxf::render_dxf(&d, &DxfOptions::default());
                    if let Some(o) = &out_path {
                        write_dxf_file(&d, &o.to_string_lossy(), true)?;
                    }
                    s
                }
                _ => {
                    let s = summary_json(&d, &[], &[]);
                    if let Some(o) = &out_path {
                        write_json_file(&d, &o.to_string_lossy(), &[], &[])?;
                    }
                    s
                }
            };
            Ok(text)
        }
        other => Err(format!("unknown tool '{other}'")),
    }
}

fn cmd_mcp(args: &Args) -> Result<i32, String> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for (k, v) in &args.kv {
        if k == "root" {
            let dir = v.as_deref().ok_or("usage: chigui mcp --root DIR")?;
            let canon = std::fs::canonicalize(dir)
                .map_err(|e| format!("invalid --root '{dir}': {e}"))?;
            roots.push(canon);
        }
    }
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let req: serde_json::Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
        let id = match req.get("id") {
            Some(v) => v.clone(),
            None => continue, // notification
        };
        let mut response = serde_json::json!({"jsonrpc": "2.0", "id": id});
        match method {
            "initialize" => {
                response["result"] = serde_json::json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "chigui", "version": VERSION}
                });
            }
            "ping" => {
                response["result"] = serde_json::json!({});
            }
            "tools/list" => {
                response["result"] = serde_json::json!({"tools": mcp_tools()});
            }
            "tools/call" => {
                let name = req
                    .pointer("/params/name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let args = req.pointer("/params/arguments").cloned().unwrap_or(serde_json::json!({}));
                match mcp_call_tool(&name, &args, &roots) {
                    Ok(text) => {
                        response["result"] = serde_json::json!({
                            "content": [{"type": "text", "text": text}],
                            "isError": false
                        });
                    }
                    Err(msg) => {
                        response["result"] = serde_json::json!({
                            "content": [{"type": "text", "text": msg}],
                            "isError": true
                        });
                    }
                }
            }
            other => {
                response["error"] = serde_json::json!({"code": -32601, "message": format!("method not found: {other}")});
            }
        }
        if writeln!(out, "{}", response).is_err() {
            break;
        }
        let _ = out.flush();
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn usage() -> String {
    let text = r#"chigui {VERSION} — deterministic 2D precise-dimension drawing engine

USAGE:
  chigui eval <script.chigui> [--out FILE] [--dxf FILE] [--svg FILE] [--json FILE]
                              [--no-native-dims] [--quiet]
  chigui check <script.chigui> [--json] [--out F.json]
                              validate + lint a script (alias: lint)
  chigui spec                 print language spec JSON
  chigui sculta <input> [--views front,top,right] [--sections 0,10]
                        [--bbox-dims] [--circle-dims] [--solid]
                        [--hatch ANSI31|none] [--prefix VIEW] [--spacing 30]
                        [--no-labels] [--bin PATH] [--sheet A0..A4]
                        [--sheet-scale N] [--title "k=v,..."]
                        [--out FILE] [--dxf FILE] [--svg FILE] [--json FILE]
                              project 3D (.sculta/.glb/.stl/.obj) to 2D views
                              and sections (alias: project)
  chigui project <input> ...  same as sculta (also accepts --view)
  chigui mcp [--root DIR]...  stdio MCP server (tools: eval/inspect/export/
                              tx/sculta); repeatable --root confines all MCP
                              file reads/writes to those directories
  chigui version              print version (also --version / -V)
  chigui help                 show this help (also --help / -h)

SHEET SCALE:
  With --sheet and no --sheet-scale, chigui automatically selects the
  smallest preferred ISO scale (1:1, 1:2, 1:5, 1:10, 1:20, 1:50, 1:100)
  whose projected content fits the sheet drawing area.

EXIT CODES:
  0 ok · 1 syntax/eval/io · 2 usage/argument · 3 strict invariant/assert

OUTPUTS:
  DXF R2010 (AC1024, UTF-8, $INSUNITS=mm, native DIMENSION + HATCH) and
  SVG 1.1 (tight or A0–A4 sheet with frame and title block).
  A failing script rolls back completely: no output file is written."#;
    text.replace("{VERSION}", VERSION)
}

fn real_main() -> i32 {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        println!("{}", usage());
        return 0;
    }
    let cmd = argv[0].as_str();
    let args = parse_args(&argv[1..]);
    if args.has("help") {
        println!("{}", usage());
        return 0;
    }
    if args.has("version") || cmd == "version" || cmd == "--version" {
        println!("chigui {VERSION}");
        return 0;
    }
    let result = match cmd {
        "eval" | "run" => cmd_eval(&args),
        "check" | "lint" => cmd_check(&args),
        "spec" => {
            println!("{SPEC_JSON}");
            Ok(0)
        }
        "sculta" | "project" => {
            let mut a = args;
            if cmd == "project" {
                if let Some(v) = a.opt("view").map(|s| s.to_string()) {
                    if a.opt("views").is_none() {
                        a.kv.push(("views".into(), Some(v)));
                    }
                }
            }
            cmd_sculta(&a)
        }
        "mcp" => cmd_mcp(&args).map_err(|e| format!("mcp: {e}")),
        "help" | "-h" | "--help" => {
            println!("{}", usage());
            Ok(0)
        }
        other => Err(format!("unknown command '{other}' (try: chigui help)")),
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e}");
            if e.starts_with("usage:") || e.starts_with("unknown command") || e.starts_with("mcp:") {
                2
            } else {
                1
            }
        }
    }
}

fn main() {
    std::process::exit(real_main());
}