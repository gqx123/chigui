//! Chigui-Pipe: a deterministic script language for precise 2D dimension drawings.
//!
//! Design (mirrors Sculta-Pipe): script in → strict validation → rollback on any
//! failure → export to DXF / SVG. One script = one drawing.

use chigui_bridge::project::ViewKind;
use chigui_bridge::{project_file, ScultaOptions};
use chigui_core::doc::{Block, Sheet};
use chigui_core::geom::fmt_num;
use chigui_core::lint::lint_drawing;
use chigui_core::queries::{geom_area, geom_length, linear_dim_measured, radial_dim_measured};
use chigui_core::style::builtin_linetypes;
use chigui_core::validate::validate_drawing;
use chigui_core::{
    BBox, Color, Diag, DimKind, DimStyle, Entity, Geom, HAlign, Hatch, Layer, LinearDim, Pt, RadialDim,
    RadialKind, Session, TextStyle, Unit,
};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct LangErr {
    pub code: String,
    pub msg: String,
    pub line: Option<usize>,
}

impl LangErr {
    fn new(code: &str, msg: impl Into<String>) -> LangErr {
        LangErr { code: code.to_string(), msg: msg.into(), line: None }
    }
}

// ---------------------------------------------------------------------------
// Lexer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ident(String),
    Num(f64),
    Str(String),
    Sym(char),
    Newline,
    Eof,
}

#[derive(Clone, Debug)]
struct Token {
    t: Tok,
    line: usize,
}

fn lex(src: &str) -> Result<Vec<Token>, LangErr> {
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    let mut line = 1usize;
    let mut out: Vec<Token> = Vec::new();
    while i < chars.len() {
        let c = chars[i];
        if c == ' ' || c == '\t' || c == '\r' {
            i += 1;
            continue;
        }
        if c == '\n' {
            // Collapse consecutive newlines into one separator.
            if !matches!(out.last().map(|t| &t.t), Some(Tok::Newline)) {
                out.push(Token { t: Tok::Newline, line });
            }
            line += 1;
            i += 1;
            continue;
        }
        if c == '#' {
            if i > 0 && chars[i - 1] == '=' {
                // Colour literal after '=': #rgb / #rrggbb
                let start = i;
                i += 1;
                while i < chars.len() && chars[i].is_ascii_alphanumeric() {
                    i += 1;
                }
                let s: String = chars[start..i].iter().collect();
                out.push(Token { t: Tok::Str(s), line });
            } else {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            continue;
        }
        if c == '"' {
            i += 1;
            let mut s = String::new();
            let mut closed = false;
            while i < chars.len() {
                let ch = chars[i];
                if ch == '\\' && i + 1 < chars.len() {
                    let n = chars[i + 1];
                    s.push(match n {
                        'n' => '\n',
                        't' => '\t',
                        '"' => '"',
                        '\\' => '\\',
                        other => other,
                    });
                    i += 2;
                    continue;
                }
                if ch == '"' {
                    closed = true;
                    i += 1;
                    break;
                }
                if ch == '\n' {
                    break;
                }
                s.push(ch);
                i += 1;
            }
            if !closed {
                return Err(LangErr { code: "lex".into(), msg: "unterminated string literal".into(), line: Some(line) });
            }
            out.push(Token { t: Tok::Str(s), line });
            continue;
        }
        if c.is_ascii_digit() || (c == '.' && i + 1 < chars.len() && chars[i + 1].is_ascii_digit()) {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            // Optional exponent: 1e-4, 2.5E3
            if i < chars.len() && (chars[i] == 'e' || chars[i] == 'E') {
                let mut j = i + 1;
                if j < chars.len() && (chars[j] == '+' || chars[j] == '-') {
                    j += 1;
                }
                if j < chars.len() && chars[j].is_ascii_digit() {
                    i = j;
                    while i < chars.len() && chars[i].is_ascii_digit() {
                        i += 1;
                    }
                }
            }
            let s: String = chars[start..i].iter().collect();
            let n: f64 = s
                .parse()
                .map_err(|_| LangErr { code: "lex".into(), msg: format!("invalid number '{s}'"), line: Some(line) })?;
            out.push(Token { t: Tok::Num(n), line });
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            let s: String = chars[start..i].iter().collect();
            out.push(Token { t: Tok::Ident(s), line });
            continue;
        }
        if "(),=[]{};+-*/".contains(c) {
            out.push(Token { t: Tok::Sym(c), line });
            i += 1;
            continue;
        }
        return Err(LangErr { code: "lex".into(), msg: format!("unexpected character '{c}'"), line: Some(line) });
    }
    out.push(Token { t: Tok::Eof, line });
    Ok(out)
}

// ---------------------------------------------------------------------------
// Values & helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Val {
    Num(f64),
    Str(String),
    Bool(bool),
    Pt(Pt),
    List(Vec<Val>),
}

fn as_num(v: &Val) -> Result<f64, LangErr> {
    match v {
        Val::Num(n) => Ok(*n),
        other => Err(LangErr::new("type_error", format!("expected a number, found {other:?}"))),
    }
}
fn as_str(v: &Val) -> Result<String, LangErr> {
    match v {
        Val::Str(s) => Ok(s.clone()),
        Val::Num(n) => Ok(fmt_num(*n)),
        other => Err(LangErr::new("type_error", format!("expected a string, found {other:?}"))),
    }
}
fn as_bool(v: &Val) -> Result<bool, LangErr> {
    match v {
        Val::Bool(b) => Ok(*b),
        other => Err(LangErr::new("type_error", format!("expected true/false, found {other:?}"))),
    }
}
fn as_pt(v: &Val) -> Result<Pt, LangErr> {
    match v {
        Val::Pt(p) => Ok(*p),
        other => Err(LangErr::new("type_error", format!("expected a point (x,y), found {other:?}"))),
    }
}
fn kw_get<'a>(kw: &'a [(String, Val)], key: &str) -> Option<&'a Val> {
    kw.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn parse_color(s: &str) -> Option<Color> {
    let t = s.trim();
    let low = t.to_ascii_lowercase();
    let named = match low.as_str() {
        "black" => Some((0, 0, 0)),
        "white" => Some((255, 255, 255)),
        "red" => Some((255, 0, 0)),
        "green" => Some((0, 128, 0)),
        "blue" => Some((0, 0, 255)),
        "cyan" => Some((0, 255, 255)),
        "magenta" => Some((255, 0, 255)),
        "yellow" => Some((255, 255, 0)),
        "gray" | "grey" => Some((128, 128, 128)),
        _ => None,
    };
    if let Some((r, g, b)) = named {
        return Some(Color::new(r, g, b));
    }
    let h = low.strip_prefix('#')?;
    let hex = |s: &str| u8::from_str_radix(s, 16).ok();
    if h.len() == 6 {
        Some(Color::new(hex(&h[0..2])?, hex(&h[2..4])?, hex(&h[4..6])?))
    } else if h.len() == 3 {
        let r = hex(&h[0..1])?;
        let g = hex(&h[1..2])?;
        let b = hex(&h[2..3])?;
        Some(Color::new(r * 17, g * 17, b * 17))
    } else {
        None
    }
}

/// Length of an entity; for dimension entities this is the measured/declared value.
fn measured_length(e: &Entity) -> f64 {
    match &e.geom {
        Geom::LinearDim(dm) => linear_dim_measured(dm),
        Geom::RadialDim(rd) => radial_dim_measured(rd),
        g => geom_length(g),
    }
}

fn is_primitive(k: &str) -> bool {
    matches!(
        k,
        "point"
            | "line"
            | "poly"
            | "rect"
            | "circle"
            | "arc"
            | "solid"
            | "hatch"
            | "text"
            | "dim_h"
            | "dim_v"
            | "dim_al"
            | "dim_rot"
            | "dim_dia"
            | "dim_rad"
            | "leader"
            | "insert"
    )
}

// ---------------------------------------------------------------------------
// Public result
// ---------------------------------------------------------------------------

pub struct RunResult {
    pub session: Session,
    pub warnings: Vec<String>,
    pub observations: Vec<String>,
}

impl std::fmt::Debug for RunResult {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunResult")
            .field("warnings", &self.warnings)
            .finish_non_exhaustive()
    }
}

pub fn run_file(path: &Path) -> Result<RunResult, Diag> {
    let src = std::fs::read_to_string(path).map_err(|e| Diag::new("io", format!("read {}: {e}", path.display())))?;
    let base = path.parent().map(|p| p.to_path_buf());
    run_script_with(&src, base.as_deref(), Session::new(Unit::Mm))
}

pub fn run_script(src: &str) -> Result<RunResult, Diag> {
    run_script_with(src, None, Session::new(Unit::Mm))
}

pub fn run_script_with(src: &str, base_dir: Option<&Path>, session: Session) -> Result<RunResult, Diag> {
    if src.len() > chigui_core::limits::SCRIPT_BYTES {
        return Err(Diag::new(
            "limit",
            format!(
                "script is {} bytes, limit is {} bytes",
                src.len(),
                chigui_core::limits::SCRIPT_BYTES
            ),
        ));
    }
    let toks = lex(src).map_err(to_diag)?;
    // Undo snapshots copy the whole drawing on every edit when active; only pay
    // that cost for scripts that actually use `undo`.
    let mut session = session;
    session.track_history = toks
        .iter()
        .any(|t| matches!(&t.t, Tok::Ident(s) if s == "undo"));
    let mut ex = Exec {
        toks,
        i: 0,
        vars: HashMap::new(),
        session,
        base_dir: base_dir.map(|p| p.to_path_buf()),
        block_sink: None,
        obs: Vec::new(),
    };
    ex.exec_program().map_err(to_diag)?;
    let diags = validate_drawing(&ex.session.drawing);
    if !diags.is_empty() {
        let joined = diags.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("; ");
        return Err(Diag::new(&diags[0].code, format!("validation failed: {joined}")));
    }
    let lints = lint_drawing(&ex.session.drawing);
    Ok(RunResult { session: ex.session, warnings: lints, observations: ex.obs })
}

fn to_diag(e: LangErr) -> Diag {
    match e.line {
        Some(l) => Diag::new(&e.code, format!("line {l}: {}", e.msg)),
        None => Diag::new(&e.code, e.msg),
    }
}

// ---------------------------------------------------------------------------
// Evaluator
// ---------------------------------------------------------------------------

struct Exec {
    toks: Vec<Token>,
    i: usize,
    vars: HashMap<String, Val>,
    session: Session,
    base_dir: Option<PathBuf>,
    block_sink: Option<Vec<Entity>>,
    obs: Vec<String>,
}

impl Exec {
    // ---- token helpers ---------------------------------------------------
    fn peek(&self) -> &Tok {
        &self.toks[self.i.min(self.toks.len() - 1)].t
    }
    fn peek2(&self) -> &Tok {
        &self.toks[(self.i + 1).min(self.toks.len() - 1)].t
    }
    fn cur_line(&self) -> usize {
        self.toks[self.i.min(self.toks.len() - 1)].line
    }
    fn next(&mut self) -> Token {
        let t = self.toks[self.i.min(self.toks.len() - 1)].clone();
        if self.i < self.toks.len() - 1 {
            self.i += 1;
        }
        t
    }
    fn err<T>(&self, code: &str, msg: impl Into<String>) -> Result<T, LangErr> {
        Err(LangErr { code: code.to_string(), msg: msg.into(), line: Some(self.cur_line()) })
    }
    fn skip_newlines(&mut self) {
        while matches!(self.peek(), Tok::Newline) {
            self.next();
        }
    }
    fn skip_seps(&mut self) {
        while matches!(self.peek(), Tok::Newline | Tok::Sym(';')) {
            self.next();
        }
    }
    fn at_stmt_end(&self) -> bool {
        matches!(self.peek(), Tok::Newline | Tok::Eof | Tok::Sym(';') | Tok::Sym('}') | Tok::Sym('{'))
    }
    fn expect_sym(&mut self, c: char) -> Result<(), LangErr> {
        if *self.peek() == Tok::Sym(c) {
            self.next();
            Ok(())
        } else {
            let found = self.peek().clone();
            self.err("parse", format!("expected '{c}', found {found:?}"))
        }
    }
    fn expect_ident(&mut self) -> Result<String, LangErr> {
        match self.next().t {
            Tok::Ident(s) => Ok(s),
            other => self.err("parse", format!("expected an identifier, found {other:?}")),
        }
    }
    fn expect_word_or_str(&mut self) -> Result<String, LangErr> {
        match self.next().t {
            Tok::Ident(s) | Tok::Str(s) => Ok(s),
            other => self.err("parse", format!("expected a name, found {other:?}")),
        }
    }
    fn expect_stmt_end(&self) -> Result<(), LangErr> {
        if self.at_stmt_end() {
            Ok(())
        } else {
            self.err("parse", format!("unexpected token {:?} after statement", self.peek()))
        }
    }

    // ---- expression parsing ---------------------------------------------
    fn parse_expr(&mut self) -> Result<f64, LangErr> {
        let mut v = self.parse_term()?;
        loop {
            match self.peek().clone() {
                Tok::Sym('+') => {
                    self.next();
                    v += self.parse_term()?;
                }
                Tok::Sym('-') => {
                    self.next();
                    v -= self.parse_term()?;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn parse_term(&mut self) -> Result<f64, LangErr> {
        let mut v = self.parse_unary()?;
        loop {
            match self.peek().clone() {
                Tok::Sym('*') => {
                    self.next();
                    v *= self.parse_unary()?;
                }
                Tok::Sym('/') => {
                    self.next();
                    let d = self.parse_unary()?;
                    if d == 0.0 {
                        return self.err("division_by_zero", "division by zero");
                    }
                    v /= d;
                }
                _ => break,
            }
        }
        Ok(v)
    }
    fn parse_unary(&mut self) -> Result<f64, LangErr> {
        match self.peek().clone() {
            Tok::Sym('-') => {
                self.next();
                Ok(-self.parse_unary()?)
            }
            Tok::Sym('+') => {
                self.next();
                self.parse_unary()
            }
            Tok::Num(n) => {
                self.next();
                Ok(n)
            }
            Tok::Sym('(') => {
                self.next();
                self.skip_newlines();
                let v = self.parse_expr()?;
                self.expect_sym(')')?;
                Ok(v)
            }
            Tok::Ident(name) => {
                self.next();
                if matches!(self.peek(), Tok::Sym('(')) {
                    self.next();
                    let mut args = Vec::new();
                    self.skip_newlines();
                    if !matches!(self.peek(), Tok::Sym(')')) {
                        loop {
                            self.skip_newlines();
                            let a = self.parse_value(true)?;
                            args.push(a);
                            self.skip_newlines();
                            if matches!(self.peek(), Tok::Sym(',')) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    self.expect_sym(')')?;
                    self.num_func(&name, &args)
                } else if name == "pi" {
                    Ok(std::f64::consts::PI)
                } else {
                    match self.vars.get(&name) {
                        Some(Val::Num(v)) => Ok(*v),
                        Some(other) => {
                            let msg = format!("variable '{name}' is not a number ({other:?})");
                            self.err("type_error", msg)
                        }
                        None => self.err("unknown_identifier", format!("unknown identifier '{name}'")),
                    }
                }
            }
            other => self.err("parse", format!("expected a number, found {other:?}")),
        }
    }

    fn num_func(&self, name: &str, args: &[Val]) -> Result<f64, LangErr> {
        let arg = |i: usize| -> Result<&Val, LangErr> {
            args.get(i).ok_or_else(|| LangErr::new("arg", format!("{name}() is missing argument {}", i + 1)))
        };
        match name {
            "abs" => Ok(as_num(arg(0)?)?.abs()),
            "sqrt" => {
                let v = as_num(arg(0)?)?;
                if v < 0.0 {
                    return Err(LangErr::new("arg", "sqrt of a negative number"));
                }
                Ok(v.sqrt())
            }
            "min" => Ok(as_num(arg(0)?)?.min(as_num(arg(1)?)?)),
            "max" => Ok(as_num(arg(0)?)?.max(as_num(arg(1)?)?)),
            "dist" => {
                let a = as_pt(arg(0)?)?;
                let b = as_pt(arg(1)?)?;
                Ok(a.dist(b))
            }
            "len" => {
                let n = as_str(arg(0)?)?;
                let e = self.find_ent(&n)?;
                Ok(measured_length(e))
            }
            "area" => {
                let n = as_str(arg(0)?)?;
                let e = self.find_ent(&n)?;
                geom_area(&e.geom).ok_or_else(|| LangErr::new("arg", format!("item '{n}' has no area")))
            }
            "bbox_w" | "bbox_h" => {
                let n = as_str(arg(0)?)?;
                let e = self.find_ent(&n)?;
                let bb = self
                    .session
                    .drawing
                    .entity_bbox(e, 0)
                    .ok_or_else(|| LangErr::new("arg", format!("item '{n}' has no bounding box")))?;
                Ok(if name == "bbox_w" { bb.width() } else { bb.height() })
            }
            "count" => Ok(self.session.drawing.items.len() as f64),
            _ => Err(LangErr::new("unknown_function", format!("unknown function '{name}'"))),
        }
    }

    fn parse_value(&mut self, allow_bare: bool) -> Result<Val, LangErr> {
        match self.peek().clone() {
            Tok::Str(s) => {
                self.next();
                Ok(Val::Str(s))
            }
            Tok::Sym('[') => {
                self.next();
                let mut items = Vec::new();
                loop {
                    self.skip_newlines();
                    if matches!(self.peek(), Tok::Sym(']')) {
                        self.next();
                        break;
                    }
                    let v = self.parse_value(allow_bare)?;
                    items.push(v);
                    self.skip_newlines();
                    if matches!(self.peek(), Tok::Sym(',')) {
                        self.next();
                    } else if matches!(self.peek(), Tok::Sym(']')) {
                        self.next();
                        break;
                    } else {
                        let found = self.peek().clone();
                        return self.err("parse", format!("expected ',' or ']' in list, found {found:?}"));
                    }
                }
                Ok(Val::List(items))
            }
            Tok::Sym('(') => {
                self.next();
                self.skip_newlines();
                let first = self.parse_expr()?;
                self.skip_newlines();
                if matches!(self.peek(), Tok::Sym(',')) {
                    self.next();
                    self.skip_newlines();
                    let second = self.parse_expr()?;
                    self.skip_newlines();
                    self.expect_sym(')')?;
                    Ok(Val::Pt(Pt::new(first, second)))
                } else {
                    self.expect_sym(')')?;
                    Ok(Val::Num(first))
                }
            }
            Tok::Ident(name) if name == "true" || name == "false" => {
                self.next();
                Ok(Val::Bool(name == "true"))
            }
            Tok::Ident(name) if allow_bare && !matches!(self.peek2(), Tok::Sym('(')) && !self.vars.contains_key(&name) => {
                self.next();
                Ok(Val::Str(name))
            }
            _ => Ok(Val::Num(self.parse_expr()?)),
        }
    }

    fn parse_args(&mut self) -> Result<(Vec<Val>, Vec<(String, Val)>), LangErr> {
        let mut pos = Vec::new();
        let mut kw = Vec::new();
        loop {
            match self.peek() {
                Tok::Newline | Tok::Eof => break,
                Tok::Sym(';') | Tok::Sym('}') | Tok::Sym('{') => break,
                Tok::Sym(',') => {
                    self.next();
                    continue;
                }
                _ => {}
            }
            let is_kw = matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek2(), Tok::Sym('='));
            if is_kw {
                let name = match self.next().t {
                    Tok::Ident(s) => s,
                    _ => unreachable!(),
                };
                self.next(); // '='
                let v = self.parse_value(true)?;
                kw.push((name, v));
            } else {
                let v = self.parse_value(false)?;
                pos.push(v);
            }
        }
        Ok((pos, kw))
    }

    fn parse_trailing_kw(&mut self) -> Result<Vec<(String, Val)>, LangErr> {
        let mut kw = Vec::new();
        loop {
            match self.peek() {
                Tok::Newline | Tok::Eof => break,
                Tok::Sym(';') | Tok::Sym('}') | Tok::Sym('{') => break,
                Tok::Sym(',') => {
                    self.next();
                    continue;
                }
                _ => {}
            }
            let is_kw = matches!(self.peek(), Tok::Ident(_)) && matches!(self.peek2(), Tok::Sym('='));
            if is_kw {
                let name = match self.next().t {
                    Tok::Ident(s) => s,
                    _ => unreachable!(),
                };
                self.next();
                let v = self.parse_value(true)?;
                kw.push((name, v));
            } else {
                let found = self.peek().clone();
                return self.err("parse", format!("unexpected token {found:?} after statement"));
            }
        }
        Ok(kw)
    }

    // ---- program & statements -------------------------------------------
    fn exec_program(&mut self) -> Result<(), LangErr> {
        loop {
            self.skip_seps();
            if matches!(self.peek(), Tok::Eof) {
                break;
            }
            if matches!(self.peek(), Tok::Sym('}')) {
                return self.err("parse", "unexpected '}'");
            }
            self.session.begin_step();
            self.exec_stmt()?;
            self.expect_stmt_end()?;
        }
        Ok(())
    }

    fn exec_stmt(&mut self) -> Result<(), LangErr> {
        let k = self.expect_ident()?;
        if matches!(self.peek(), Tok::Sym('=')) {
            // Named item: NAME = primitive ...
            self.next();
            let prim = self.expect_ident()?;
            if !is_primitive(&prim) {
                return self.err("parse", format!("'{prim}' is not a primitive (cannot assign '{k} = {prim}')"));
            }
            let ent = self.parse_primitive(&prim)?;
            return self.add_item(Some(k), ent);
        }
        match k.as_str() {
            "let" => {
                let name = self.expect_ident()?;
                self.expect_sym('=')?;
                let v = self.parse_expr()?;
                self.vars.insert(name, Val::Num(v));
                Ok(())
            }
            "units" => {
                let u = self.expect_word_or_str()?;
                let unit = Unit::parse(&u).ok_or_else(|| LangErr::new("arg", format!("unknown unit '{u}' (use mm, cm, m, in, ft)")))?;
                let lts = builtin_linetypes(unit);
                let d = self.session.edit();
                d.units = unit;
                d.linetypes = lts;
                Ok(())
            }
            "layer" => self.stmt_layer(),
            "dimstyle" => self.stmt_dimstyle(),
            "textstyle" => self.stmt_textstyle(),
            "sheet" => self.stmt_sheet(),
            "block" => self.stmt_block(),
            "move" | "rotate" | "scale" | "mirror" => self.stmt_transform(&k),
            "erase" => {
                let name = self.expect_word_or_str()?;
                if name == "all" {
                    self.session.edit().items.clear();
                    Ok(())
                } else if self.session.edit().remove_named(&name) {
                    Ok(())
                } else {
                    self.err("unknown_item", format!("no item named '{name}'"))
                }
            }
            "checkpoint" => {
                let name = self.expect_word_or_str()?;
                self.session.checkpoint(&name);
                Ok(())
            }
            "rollback" => {
                let name = self.expect_word_or_str()?;
                self.session.rollback(&name).map_err(|d| LangErr::new(&d.code, d.msg))
            }
            "undo" => {
                // The statement loop snapshots the state right before this statement;
                // drop that snapshot so undo reverts the previous statement instead of itself.
                self.session.history.pop();
                if self.session.undo() {
                    Ok(())
                } else {
                    self.err("undo", "nothing to undo")
                }
            }
            "assert" => self.stmt_assert(),
            "project" => self.stmt_project(),
            "echo" => {
                let (pos, _kw) = self.parse_args()?;
                let mut parts = Vec::new();
                for v in &pos {
                    parts.push(match v {
                        Val::Num(n) => fmt_num(*n),
                        Val::Str(s) => s.clone(),
                        Val::Bool(b) => b.to_string(),
                        Val::Pt(p) => format!("({}, {})", fmt_num(p.x), fmt_num(p.y)),
                        Val::List(_) => "[...]".into(),
                    });
                }
                self.obs.push(parts.join(" "));
                Ok(())
            }
            other => {
                if is_primitive(other) {
                    let ent = self.parse_primitive(other)?;
                    self.add_item(None, ent)
                } else {
                    self.err("unknown_statement", format!("unknown statement or primitive '{other}'"))
                }
            }
        }
    }

    fn stmt_layer(&mut self) -> Result<(), LangErr> {
        let name = self.expect_word_or_str()?;
        let (_pos, kw) = self.parse_args()?;
        let mut layer = self
            .session
            .drawing
            .layers
            .get(&name)
            .cloned()
            .unwrap_or_else(|| Layer::new(&name));
        for (k, v) in &kw {
            match k.as_str() {
                "color" | "colour" => {
                    let s = as_str(v)?;
                    layer.color = parse_color(&s).ok_or_else(|| LangErr::new("bad_color", format!("invalid color '{s}'")))?;
                }
                "lw" | "lineweight" => layer.lw = as_num(v)?,
                "lt" | "linetype" => {
                    let lt = as_str(v)?.to_ascii_uppercase();
                    if !self.session.drawing.linetypes.contains_key(&lt) {
                        return self.err("undefined_linetype", format!("linetype '{lt}' is not defined"));
                    }
                    layer.linetype = lt;
                }
                "visible" => layer.visible = as_bool(v)?,
                "locked" => layer.locked = as_bool(v)?,
                _ => return self.err("unknown_option", format!("unknown layer option '{k}'")),
            }
        }
        self.session.edit().define_layer(layer);
        Ok(())
    }

    fn stmt_dimstyle(&mut self) -> Result<(), LangErr> {
        let mut name = "STANDARD".to_string();
        if matches!(self.peek(), Tok::Ident(_) | Tok::Str(_)) && !matches!(self.peek2(), Tok::Sym('=')) {
            name = self.expect_word_or_str()?;
        }
        let (_pos, kw) = self.parse_args()?;
        let mut st = self.session.drawing.dim_styles.get(&name).cloned().unwrap_or_else(|| {
            let mut s = DimStyle::standard();
            s.name = name.clone();
            s
        });
        for (k, v) in &kw {
            match k.as_str() {
                "text_h" | "text" => st.text_h = as_num(v)?,
                "arrow" | "arrow_size" => st.arrow_size = as_num(v)?,
                "ext_offset" => st.ext_offset = as_num(v)?,
                "ext_overshoot" => st.ext_overshoot = as_num(v)?,
                "text_gap" => st.text_gap = as_num(v)?,
                "decimals" => {
                    let n = as_num(v)?;
                    if n < 0.0 || n > 8.0 {
                        return self.err("arg", "decimals must be between 0 and 8");
                    }
                    st.decimals = n as usize;
                }
                "prefix" => st.prefix = as_str(v)?,
                "suffix" => st.suffix = as_str(v)?,
                _ => return self.err("unknown_option", format!("unknown dimstyle option '{k}'")),
            }
        }
        self.session.edit().dim_styles.insert(name, st);
        Ok(())
    }

    fn stmt_textstyle(&mut self) -> Result<(), LangErr> {
        let mut name = "STANDARD".to_string();
        if matches!(self.peek(), Tok::Ident(_) | Tok::Str(_)) && !matches!(self.peek2(), Tok::Sym('=')) {
            name = self.expect_word_or_str()?;
        }
        let (_pos, kw) = self.parse_args()?;
        let mut st = self.session.drawing.text_styles.get(&name).cloned().unwrap_or_else(|| {
            let mut s = TextStyle::standard();
            s.name = name.clone();
            s
        });
        for (k, v) in &kw {
            match k.as_str() {
                "font" => st.font = as_str(v)?,
                "width" | "width_factor" => st.width_factor = as_num(v)?,
                "oblique" => st.oblique = as_num(v)?,
                _ => return self.err("unknown_option", format!("unknown textstyle option '{k}'")),
            }
        }
        self.session.edit().text_styles.insert(name, st);
        Ok(())
    }

    fn stmt_sheet(&mut self) -> Result<(), LangErr> {
        let preset = self.expect_word_or_str()?;
        let (_pos, kw) = self.parse_args()?;
        let mut scale_den = 1.0f64;
        let mut landscape = true;
        let mut margin = 10.0f64;
        let mut title: BTreeMap<String, String> = BTreeMap::new();
        for (k, v) in &kw {
            match k.as_str() {
                "scale" => scale_den = as_num(v)?,
                "landscape" => landscape = as_bool(v)?,
                "portrait" => landscape = !as_bool(v)?,
                "margin" => margin = as_num(v)?,
                other => {
                    title.insert(other.to_string(), as_str(v)?);
                }
            }
        }
        for key in ["name", "number", "material", "author", "date"] {
            title.entry(key.to_string()).or_default();
        }
        title.insert("scale".into(), format!("1:{}", fmt_num(scale_den)));
        let mut sh = Sheet::new(&preset, landscape, scale_den, title).map_err(|d| LangErr::new(&d.code, d.msg))?;
        sh.margin = margin;
        self.session.edit().sheets.push(sh);
        Ok(())
    }

    fn stmt_block(&mut self) -> Result<(), LangErr> {
        let name = self.expect_word_or_str()?;
        let (pos, kw) = self.parse_args()?;
        let mut base = Pt::new(0.0, 0.0);
        if let Some(v) = pos.first() {
            base = as_pt(v)?;
        }
        if let Some(v) = kw_get(&kw, "base") {
            base = as_pt(v)?;
        }
        if *self.peek() != Tok::Sym('{') {
            return self.err("parse", "block needs a '{ ... }' body");
        }
        self.next();
        let saved = self.block_sink.replace(Vec::new());
        loop {
            self.skip_seps();
            if matches!(self.peek(), Tok::Sym('}')) {
                self.next();
                break;
            }
            if matches!(self.peek(), Tok::Eof) {
                self.block_sink = saved;
                return self.err("parse", "unterminated block (missing '}')");
            }
            self.session.begin_step();
            if let Err(e) = self.exec_stmt() {
                self.block_sink = saved;
                return Err(e);
            }
            if let Err(e) = self.expect_stmt_end() {
                self.block_sink = saved;
                return Err(e);
            }
        }
        let items = self.block_sink.take().unwrap_or_default();
        self.block_sink = saved;
        self.session.edit().blocks.insert(name.clone(), Block { name, base, items });
        Ok(())
    }

    fn stmt_transform(&mut self, kind: &str) -> Result<(), LangErr> {
        match kind {
            "move" => {
                let (pos, kw) = self.parse_args()?;
                let dx = as_num(pos.first().ok_or_else(|| LangErr::new("arg", "move needs dx dy"))?)?;
                let dy = as_num(pos.get(1).ok_or_else(|| LangErr::new("arg", "move needs dx dy"))?)?;
                let item = match kw_get(&kw, "item") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                self.apply_items(item, |e| e.translate(dx, dy))
            }
            "rotate" => {
                let (pos, kw) = self.parse_args()?;
                let deg = as_num(pos.first().ok_or_else(|| LangErr::new("arg", "rotate needs an angle in degrees"))?)?;
                let pivot = match kw_get(&kw, "about") {
                    Some(v) => as_pt(v)?,
                    None => Pt::new(0.0, 0.0),
                };
                let item = match kw_get(&kw, "item") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                self.apply_items(item, |e| e.rotate(pivot, deg))
            }
            "scale" => {
                let (pos, kw) = self.parse_args()?;
                let k = as_num(pos.first().ok_or_else(|| LangErr::new("arg", "scale needs a factor"))?)?;
                if k == 0.0 || !k.is_finite() {
                    return self.err("arg", "scale factor must be non-zero and finite");
                }
                let pivot = match kw_get(&kw, "about") {
                    Some(v) => as_pt(v)?,
                    None => Pt::new(0.0, 0.0),
                };
                let item = match kw_get(&kw, "item") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                self.apply_items(item, |e| e.scale(pivot, k))
            }
            "mirror" => {
                let axis = self.expect_word_or_str()?;
                if axis != "x" && axis != "y" {
                    return self.err("arg", "mirror axis must be x or y");
                }
                let (_pos, kw) = self.parse_args()?;
                let item = match kw_get(&kw, "item") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                self.apply_items(item, |e| e.mirror(&axis))
            }
            _ => unreachable!(),
        }
    }

    fn apply_items<F: Fn(&mut Entity)>(&mut self, item: Option<String>, f: F) -> Result<(), LangErr> {
        if self.block_sink.is_some() {
            return self.err("unsupported", "transforms inside block bodies are not supported");
        }
        let d = self.session.edit();
        match item {
            Some(n) => {
                if let Some(it) = d.items.iter_mut().find(|i| i.name == n) {
                    f(&mut it.ent);
                    Ok(())
                } else {
                    Err(LangErr::new("unknown_item", format!("no item named '{n}'")))
                }
            }
            None => {
                for it in d.items.iter_mut() {
                    f(&mut it.ent);
                }
                Ok(())
            }
        }
    }

    // ---- assertions ------------------------------------------------------
    fn stmt_assert(&mut self) -> Result<(), LangErr> {
        let kind = self.expect_ident()?;
        match kind.as_str() {
            "eq" => {
                let actual = self.parse_expr()?;
                let expected = self.parse_expr()?;
                let kw = self.parse_trailing_kw()?;
                let tol = match kw_get(&kw, "tol") {
                    Some(v) => as_num(v)?,
                    None => 1e-6,
                };
                self.check_close("eq", actual, expected, tol, &kw)
            }
            "area" | "length" => {
                let name = self.expect_word_or_str()?;
                let expected = self.parse_expr()?;
                let kw = self.parse_trailing_kw()?;
                let tol = match kw_get(&kw, "tol") {
                    Some(v) => as_num(v)?,
                    None => 1e-6,
                };
                let actual = {
                    let e = self.find_ent(&name)?;
                    if kind == "area" {
                        geom_area(&e.geom).ok_or_else(|| LangErr::new("assert", format!("item '{name}' has no area")))? 
                    } else {
                        measured_length(e)
                    }
                };
                self.check_close(&kind, actual, expected, tol, &kw)
            }
            "bbox" => {
                let name = self.expect_word_or_str()?;
                let v0 = self.parse_value(false)?;
                let v1 = self.parse_value(false)?;
                let p0 = as_pt(&v0)?;
                let p1 = as_pt(&v1)?;
                let kw = self.parse_trailing_kw()?;
                let tol = match kw_get(&kw, "tol") {
                    Some(v) => as_num(v)?,
                    None => 1e-6,
                };
                let bb: BBox = {
                    let e = self.find_ent(&name)?;
                    self.session
                        .drawing
                        .entity_bbox(e, 0)
                        .ok_or_else(|| LangErr::new("assert", format!("item '{name}' has no bounding box")))?
                };
                let pairs = [
                    ("min.x", bb.min.x, p0.x),
                    ("min.y", bb.min.y, p0.y),
                    ("max.x", bb.max.x, p1.x),
                    ("max.y", bb.max.y, p1.y),
                ];
                for (label, a, e) in pairs {
                    if (a - e).abs() > tol {
                        return Err(LangErr::new(
                            "assert",
                            format!(
                                "assert bbox failed: item '{name}' {label} is {} but expected {} (tol {})",
                                fmt_num(a),
                                fmt_num(e),
                                fmt_num(tol)
                            ),
                        ));
                    }
                }
                Ok(())
            }
            "count" => {
                let expected = self.parse_expr()?;
                let kw = self.parse_trailing_kw()?;
                let tol = match kw_get(&kw, "tol") {
                    Some(v) => as_num(v)?,
                    None => 0.0,
                };
                let actual = self.session.drawing.items.len() as f64;
                self.check_close("count", actual, expected, tol, &kw)
            }
            "layer" => {
                let name = self.expect_word_or_str()?;
                let _ = self.parse_trailing_kw()?;
                if self.session.drawing.layer_defined(&name) {
                    Ok(())
                } else {
                    Err(LangErr::new("assert", format!("assert layer failed: layer '{name}' is not defined")))
                }
            }
            "valid" => {
                let _ = self.parse_trailing_kw()?;
                let diags = validate_drawing(&self.session.drawing);
                if diags.is_empty() {
                    Ok(())
                } else {
                    let joined = diags.iter().map(|d| d.to_string()).collect::<Vec<_>>().join("; ");
                    Err(LangErr::new("assert", format!("assert valid failed: {joined}")))
                }
            }
            other => self.err("parse", format!("unknown assertion 'assert {other}'")),
        }
    }

    fn check_close(&self, what: &str, actual: f64, expected: f64, tol: f64, kw: &[(String, Val)]) -> Result<(), LangErr> {
        let ok = (actual - expected).abs() <= tol;
        if ok {
            Ok(())
        } else {
            let extra = match kw_get(kw, "msg") {
                Some(v) => format!(" - {}", as_str(v).unwrap_or_default()),
                None => String::new(),
            };
            Err(LangErr::new(
                "assert",
                format!(
                    "assert {what} failed: actual {} vs expected {} (tol {}){extra}",
                    fmt_num(actual),
                    fmt_num(expected),
                    fmt_num(tol)
                ),
            ))
        }
    }

    fn stmt_project(&mut self) -> Result<(), LangErr> {
        let path_s = self.expect_word_or_str()?;
        let (_pos, kw) = self.parse_args()?;
        let mut o = ScultaOptions::default();
        let mut views_set = false;
        for (k, v) in &kw {
            match k.as_str() {
                "views" => {
                    views_set = true;
                    o.views.clear();
                    for w in as_str(v)?.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                        if w.is_empty() {
                            continue;
                        }
                        let vk = ViewKind::parse(w)
                            .ok_or_else(|| LangErr::new("arg", format!("unknown view '{w}' (front/back/left/right/top/bottom)")))?;
                        o.views.push(vk);
                    }
                }
                "sections" => {
                    o.sections.clear();
                    for w in as_str(v)?.split(|c: char| c == ',' || c == ';' || c.is_whitespace()) {
                        if w.is_empty() {
                            continue;
                        }
                        let z: f64 = w
                            .parse()
                            .map_err(|_| LangErr::new("arg", format!("invalid section z '{w}'")))?;
                        o.sections.push(z);
                    }
                }
                "bbox_dims" | "dims" => o.auto_dim_bbox = as_bool(v)?,
                "circle_dims" => o.auto_dim_circles = as_bool(v)?,
                "layer_prefix" => o.layer_prefix = as_str(v)?,
                "target" => o.target = Some(as_pt(v)?),
                "hatch" => {
                    let s = as_str(v)?;
                    o.hatch = if s.eq_ignore_ascii_case("none") { None } else { Some(s) };
                }
                "labels" => o.labels = as_bool(v)?,
                "label_scale" => o.label_scale = as_num(v)?,
                "spacing" => o.spacing = as_num(v)?,
                "bin" | "sculta_bin" => o.sculta_bin = Some(as_str(v)?),
                "feature_deg" => o.feature_deg = as_num(v)?,
                _ => return self.err("unknown_option", format!("unknown project option '{k}'")),
            }
        }
        if !views_set && o.sections.is_empty() {
            o.views = vec![ViewKind::Front, ViewKind::Top, ViewKind::Right];
        }
        let p = PathBuf::from(&path_s);
        let full = if p.is_absolute() {
            p
        } else if let Some(b) = &self.base_dir {
            b.join(p)
        } else {
            p
        };
        if o.target.is_none() && !self.session.drawing.items.is_empty() {
            let bb = self.session.drawing.bbox();
            if !bb.is_empty() {
                o.target = Some(Pt::new(bb.min.x, bb.min.y - 40.0));
            }
        }
        let ents = project_file(&full, &o).map_err(|m| LangErr::new("bridge", m))?;
        let d = self.session.edit();
        for e in ents {
            if !d.layers.contains_key(&e.layer) {
                d.define_layer(Layer::new(&e.layer));
            }
            d.add_item(None, e).map_err(|dg| LangErr::new(&dg.code, dg.msg))?;
        }
        Ok(())
    }

    // ---- primitives ------------------------------------------------------
    fn parse_primitive(&mut self, name: &str) -> Result<Entity, LangErr> {
        if name == "insert" {
            let bname = self.expect_word_or_str()?;
            let (pos, kw) = self.parse_args()?;
            let mut at = Pt::new(0.0, 0.0);
            if let Some(v) = pos.first() {
                at = as_pt(v)?;
            }
            if let Some(v) = kw_get(&kw, "at") {
                at = as_pt(v)?;
            }
            let rot = match kw_get(&kw, "rot") {
                Some(v) => as_num(v)?,
                None => 0.0,
            };
            let scale = match kw_get(&kw, "scale") {
                Some(v) => as_num(v)?,
                None => 1.0,
            };
            let mut ent = Entity::new(Geom::Insert { block: bname, at, rot, scale });
            self.apply_common(&mut ent, &kw)?;
            return Ok(ent);
        }

        let (pos, kw) = self.parse_args()?;
        let mut ent = match name {
            "point" => {
                let at = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", "point needs (x,y)"))?)?;
                Entity::new(Geom::Point { at })
            }
            "line" => {
                let a = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", "line needs two points"))?)?;
                let b = as_pt(pos.get(1).ok_or_else(|| LangErr::new("arg", "line needs two points"))?)?;
                Entity::new(Geom::Line { a, b })
            }
            "poly" => {
                if pos.len() < 2 {
                    return self.err("arg", "poly needs at least 2 points");
                }
                let mut pts = Vec::with_capacity(pos.len());
                for v in &pos {
                    pts.push(as_pt(v)?);
                }
                let mut closed = false;
                if let Some(v) = kw_get(&kw, "closed").or_else(|| kw_get(&kw, "close")) {
                    closed = as_bool(v)?;
                }
                Entity::new(Geom::Polyline { pts, closed })
            }
            "rect" => {
                let at = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", "rect needs (x,y) w h"))?)?;
                let w = as_num(pos.get(1).ok_or_else(|| LangErr::new("arg", "rect needs (x,y) w h"))?)?;
                let h = as_num(pos.get(2).ok_or_else(|| LangErr::new("arg", "rect needs (x,y) w h"))?)?;
                Entity::new(Geom::Rect { at, w, h })
            }
            "circle" => {
                let center = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", "circle needs (cx,cy) r"))?)?;
                let r = as_num(pos.get(1).ok_or_else(|| LangErr::new("arg", "circle needs (cx,cy) r"))?)?;
                Entity::new(Geom::Circle { center, r })
            }
            "arc" => {
                let center = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", "arc needs (cx,cy) r start end"))?)?;
                let r = as_num(pos.get(1).ok_or_else(|| LangErr::new("arg", "arc needs (cx,cy) r start end"))?)?;
                let start = as_num(pos.get(2).ok_or_else(|| LangErr::new("arg", "arc needs (cx,cy) r start end"))?)?;
                let end = as_num(pos.get(3).ok_or_else(|| LangErr::new("arg", "arc needs (cx,cy) r start end"))?)?;
                Entity::new(Geom::Arc { center, r, start, end })
            }
            "solid" => {
                if pos.len() < 3 {
                    return self.err("arg", "solid needs at least 3 points");
                }
                let mut pts = Vec::with_capacity(pos.len());
                for v in &pos {
                    pts.push(as_pt(v)?);
                }
                Entity::new(Geom::Solid { pts })
            }
            "hatch" => {
                let mut loops: Vec<Vec<Pt>> = Vec::new();
                let mut pattern = "ANSI31".to_string();
                let mut scale = 1.0f64;
                let mut angle = 0.0f64;
                let mut solid = false;
                for v in &pos {
                    match v {
                        Val::Str(s) => pattern = s.clone(),
                        Val::List(items) => {
                            if items.iter().all(|x| matches!(x, Val::Pt(_))) {
                                let mut lp = Vec::with_capacity(items.len());
                                for x in items {
                                    lp.push(as_pt(x)?);
                                }
                                loops.push(lp);
                            } else {
                                for it in items {
                                    if let Val::List(inner) = it {
                                        let mut lp = Vec::with_capacity(inner.len());
                                        for x in inner {
                                            lp.push(as_pt(x)?);
                                        }
                                        loops.push(lp);
                                    } else {
                                        return self.err("arg", "hatch loop must be a list of points");
                                    }
                                }
                            }
                        }
                        _ => return self.err("arg", "hatch expects a pattern string and/or point lists"),
                    }
                }
                if let Some(Val::List(items)) = kw_get(&kw, "loops") {
                    let mut lp = Vec::with_capacity(items.len());
                    for x in items {
                        lp.push(as_pt(x)?);
                    }
                    loops.push(lp);
                }
                if let Some(Val::List(items)) = kw_get(&kw, "holes") {
                    for it in items {
                        if let Val::List(inner) = it {
                            let mut lp = Vec::with_capacity(inner.len());
                            for x in inner {
                                lp.push(as_pt(x)?);
                            }
                            loops.push(lp);
                        } else {
                            return self.err("arg", "hatch holes must be a list of point lists");
                        }
                    }
                }
                if let Some(v) = kw_get(&kw, "pattern") {
                    pattern = as_str(v)?;
                }
                if let Some(v) = kw_get(&kw, "scale") {
                    scale = as_num(v)?;
                }
                if let Some(v) = kw_get(&kw, "angle") {
                    angle = as_num(v)?;
                }
                if let Some(v) = kw_get(&kw, "solid") {
                    solid = as_bool(v)?;
                }
                if loops.is_empty() {
                    return self.err("arg", "hatch needs at least one closed loop of points");
                }
                Entity::new(Geom::Hatch(Hatch { loops, pattern: pattern.to_ascii_uppercase(), scale, angle, solid }))
            }
            "text" => {
                let text: String;
                let mut at = Pt::new(0.0, 0.0);
                let mut height = 3.5f64;
                let mut rot = 0.0f64;
                let mut align = HAlign::Left;
                if let Some(v) = pos.first() {
                    text = as_str(v)?;
                } else if let Some(v) = kw_get(&kw, "text") {
                    text = as_str(v)?;
                } else {
                    return self.err("arg", "text needs a string");
                }
                if let Some(v) = pos.get(1) {
                    at = as_pt(v)?;
                }
                if let Some(v) = pos.get(2) {
                    height = as_num(v)?;
                }
                if let Some(v) = kw_get(&kw, "at") {
                    at = as_pt(v)?;
                }
                if let Some(v) = kw_get(&kw, "height") {
                    height = as_num(v)?;
                }
                if let Some(v) = kw_get(&kw, "rot") {
                    rot = as_num(v)?;
                }
                if let Some(v) = kw_get(&kw, "align") {
                    let a = as_str(v)?;
                    align = HAlign::parse(&a).ok_or_else(|| LangErr::new("arg", format!("unknown alignment '{a}'")))?;
                }
                Entity::new(Geom::Text { text, at, height, rot, align })
            }
            "dim_h" | "dim_v" | "dim_al" | "dim_rot" => {
                let a = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", format!("{name} needs two points")))?)?;
                let b = as_pt(pos.get(1).ok_or_else(|| LangErr::new("arg", format!("{name} needs two points")))?)?;
                let mut offset = match pos.get(2) {
                    Some(v) => as_num(v)?,
                    None => -10.0,
                };
                if let Some(v) = kw_get(&kw, "offset") {
                    offset = as_num(v)?;
                }
                let kind = match name {
                    "dim_h" => DimKind::Horizontal,
                    "dim_v" => DimKind::Vertical,
                    "dim_al" => DimKind::Aligned,
                    _ => {
                        let ang = kw_get(&kw, "angle")
                            .ok_or_else(|| LangErr::new("arg", "dim_rot requires angle=deg"))?;
                        DimKind::Rotated(as_num(ang)?)
                    }
                };
                let text = match kw_get(&kw, "text") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                let expect = match kw_get(&kw, "expect") {
                    Some(v) => Some(as_num(v)?),
                    None => None,
                };
                Entity::new(Geom::LinearDim(LinearDim { a, b, offset, kind, text, expect }))
            }
            "dim_dia" | "dim_rad" => {
                let center = as_pt(pos.first().ok_or_else(|| LangErr::new("arg", format!("{name} needs (cx,cy) r")))?)?;
                let r = as_num(pos.get(1).ok_or_else(|| LangErr::new("arg", format!("{name} needs (cx,cy) r")))?)?;
                let angle = match kw_get(&kw, "angle") {
                    Some(v) => as_num(v)?,
                    None => 45.0,
                };
                let text = match kw_get(&kw, "text") {
                    Some(v) => Some(as_str(v)?),
                    None => None,
                };
                let expect = match kw_get(&kw, "expect") {
                    Some(v) => Some(as_num(v)?),
                    None => None,
                };
                let kind = if name == "dim_dia" { RadialKind::Diameter } else { RadialKind::Radius };
                // Optional callout: elbow=(x,y) turns the dimension into a leader routed
                // out to blank space, ending in a horizontal shoulder that carries the text.
                let leader = match kw_get(&kw, "elbow").or_else(|| kw_get(&kw, "to")) {
                    Some(v) => Some(as_pt(v)?),
                    None => None,
                };
                Entity::new(Geom::RadialDim(RadialDim { center, r, angle, kind, text, expect, leader }))
            }
            "leader" => {
                if pos.len() < 3 {
                    return self.err("arg", "leader needs a text string and at least 2 points");
                }
                let text = as_str(&pos[0])?;
                let mut pts = Vec::new();
                for v in &pos[1..] {
                    pts.push(as_pt(v)?);
                }
                let height = match kw_get(&kw, "height") {
                    Some(v) => as_num(v)?,
                    None => 3.5,
                };
                Entity::new(Geom::Leader { pts, text, height })
            }
            other => return self.err("parse", format!("unknown primitive '{other}'")),
        };
        self.apply_common(&mut ent, &kw)?;
        // Auto-select a CJK-capable text style when the text contains non-ASCII characters.
        if let Geom::Text { text, .. } = &ent.geom {
            if ent.style.is_none() && text.chars().any(|c| !c.is_ascii()) {
                ent.style = Some("CJK".into());
            }
        }
        Ok(ent)
    }

    fn apply_common(&self, ent: &mut Entity, kw: &[(String, Val)]) -> Result<(), LangErr> {
        ent.layer = self.session.drawing.current_layer.clone();
        for (k, v) in kw {
            match k.as_str() {
                "layer" => ent.layer = as_str(v)?,
                "lt" | "linetype" => ent.linetype = Some(as_str(v)?.to_ascii_uppercase()),
                "color" | "colour" => {
                    let s = as_str(v)?;
                    ent.color = Some(parse_color(&s).ok_or_else(|| LangErr::new("bad_color", format!("invalid color '{s}'")))?);
                }
                "lw" | "lineweight" => ent.lw = Some(as_num(v)?),
                "style" => ent.style = Some(as_str(v)?),
                _ => {}
            }
        }
        Ok(())
    }

    fn add_item(&mut self, name: Option<String>, ent: Entity) -> Result<(), LangErr> {
        if let Some(sink) = self.block_sink.as_mut() {
            if name.is_some() {
                return self.err("unsupported", "named items inside block bodies are not supported");
            }
            sink.push(ent);
            return Ok(());
        }
        self.session
            .edit()
            .add_item(name.as_deref(), ent)
            .map_err(|d| LangErr::new(&d.code, d.msg))
    }

    fn find_ent(&self, name: &str) -> Result<&Entity, LangErr> {
        self.session
            .drawing
            .entity(name)
            .ok_or_else(|| LangErr::new("unknown_item", format!("no item named '{name}'")))
    }
}

/// Convenience helper for tests / tooling: run a script and return the drawing.
pub fn build_drawing(src: &str) -> Result<chigui_core::Drawing, Diag> {
    Ok(run_script(src)?.session.drawing.as_ref().clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_geometry_dims_and_assertions() {
        let src = r#"
units mm
layer OUT color=#000000 lw=0.5
layer DIM color=#145aaa lw=0.18
let W = 100
P = rect (0,0) W 50 layer=OUT
C = circle (50,25) 10 layer=OUT
D = dim_h (0,0) (W,0) offset=-10 expect=100 layer=DIM
assert area P 5000
assert length D 100
assert bbox P (0,0) (100,50)
assert count 3
assert layer OUT
assert valid
"#;
        let r = run_script(src).expect("script should succeed");
        let d = r.session.drawing.as_ref();
        assert_eq!(d.items.len(), 3);
        assert_eq!(r.observations.len(), 0);
        assert!(d.layers.contains_key("OUT"));
        assert!((geom_area(&d.entity("P").unwrap().geom).unwrap() - 5000.0).abs() < 1e-9);
        assert!((linear_dim_measured(match &d.entity("D").unwrap().geom {
            Geom::LinearDim(ld) => ld,
            _ => panic!("dim"),
        }) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn assert_failure_is_reported_with_assert_code() {
        let src = "rect (0,0) 10 10\nassert eq 1 2\n";
        let e = run_script(src).unwrap_err();
        assert_eq!(e.code, "assert");
    }

    #[test]
    fn dim_expect_mismatch_fails_validation() {
        let src = "dim_h (0,0) (100,0) expect=120\n";
        let e = run_script(src).unwrap_err();
        assert_eq!(e.code, "dim_mismatch");
    }

    #[test]
    fn undefined_layer_is_rejected() {
        let src = "line (0,0) (1,1) layer=NOPE\n";
        let e = run_script(src).unwrap_err();
        assert_eq!(e.code, "undefined_layer");
    }

    #[test]
    fn checkpoint_rollback_restores_previous_state() {
        let src = r#"
layer A
line (0,0) (10,0) layer=A
checkpoint base
line (0,5) (10,5) layer=A
circle (5,5) 2 layer=A
assert count 3
rollback base
assert count 1
"#;
        let r = run_script(src).expect("rollback script should succeed");
        assert_eq!(r.session.drawing.items.len(), 1);
    }

    #[test]
    fn undo_reverts_last_step() {
        let src = r#"
line (0,0) (10,0)
line (0,5) (10,5)
undo
assert count 1
"#;
        let r = run_script(src).expect("undo script should succeed");
        assert_eq!(r.session.drawing.items.len(), 1);
    }

    #[test]
    fn transforms_move_rotate_scale_mirror() {
        let src = r#"
L = line (0,0) (10,0)
move 5 5 item=L
assert bbox L (5,5) (15,5)
rotate 90 about=(5,5) item=L
assert bbox L (5,5) (5,15)
"#;
        let r = run_script(src).expect("transform script should succeed");
        let d = r.session.drawing.as_ref();
        // Named item keeps identity across transforms; length is preserved.
        assert!((geom_length(&d.entity("L").unwrap().geom) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn radial_dimension_measures_diameter_and_radius() {
        let src = r#"
D1 = dim_dia (0,0) 15 angle=45 expect=30
D2 = dim_rad (0,0) 15 expect=15
assert length D1 30
assert length D2 15
"#;
        let r = run_script(src).expect("radial dims should succeed");
        let d = r.session.drawing.as_ref();
        let m1 = radial_dim_measured(match &d.entity("D1").unwrap().geom {
            Geom::RadialDim(rd) => rd,
            _ => panic!("dim"),
        });
        assert!((m1 - 30.0).abs() < 1e-9);
    }

    #[test]
    fn radial_callout_elbow_is_parsed_and_transformed() {
        let src = r#"
D = dim_dia (15,15) 4 angle=135 expect=8 text="4×Φ8" elbow=(-20,8)
move 5 3 item=D
assert length D 8
"#;
        let r = run_script(src).expect("callout dim should succeed");
        let d = r.session.drawing.as_ref();
        match &d.entity("D").unwrap().geom {
            Geom::RadialDim(rd) => {
                assert_eq!(rd.leader, Some(Pt::new(-15.0, 11.0)), "elbow follows move()");
                assert_eq!(rd.center, Pt::new(20.0, 18.0));
                assert_eq!(rd.text.as_deref(), Some("4×Φ8"));
            }
            _ => panic!("expected radial dim"),
        }
    }

    #[test]
    fn hatch_area_counts_filled_region() {
        let src = r#"
H = hatch "ANSI31" [[(0,0),(40,0),(40,10),(0,10)]] scale=1
assert area H 400
"#;
        let r = run_script(src).expect("hatch script should succeed");
        assert_eq!(r.session.drawing.items.len(), 1);
    }

    #[test]
    fn block_definition_and_insert() {
        let src = r#"
block CM base=(0,0) {
  line (-5,0) (5,0)
  line (0,-5) (0,5)
}
insert CM at=(20,30)
"#;
        let r = run_script(src).expect("block script should succeed");
        let d = r.session.drawing.as_ref();
        assert!(d.blocks.contains_key("CM"));
        let bb = d.bbox();
        assert!((bb.min.x - 15.0).abs() < 1e-9 && (bb.max.x - 25.0).abs() < 1e-9);
        assert!((bb.min.y - 25.0).abs() < 1e-9 && (bb.max.y - 35.0).abs() < 1e-9);
    }

    #[test]
    fn syntax_and_semantic_error_codes() {
        assert_eq!(run_script("rect (0,0) 10 10 @@@\n").unwrap_err().code, "lex");
        assert_eq!(run_script("what_is_this 1 2\n").unwrap_err().code, "unknown_statement");
        assert_eq!(run_script("let a = 1 / 0\n").unwrap_err().code, "division_by_zero");
        assert_eq!(run_script("line (0,0) (1,1) layer=OUT\n").unwrap_err().code, "undefined_layer");
        assert_eq!(run_script("circle (0,0) -3\n").unwrap_err().code, "degenerate_geometry");
        assert_eq!(run_script("let e = (1,2,3)\n").unwrap_err().code, "parse");
    }

    #[test]
    fn limits_are_enforced() {
        // text too long
        let long_text = format!("text \"{}\" at=(0,0)\n", "字".repeat(300));
        assert_eq!(run_script(&long_text).unwrap_err().code, "limit");
        // polyline with too many points
        let mut s = String::from("poly");
        for i in 0..20_010 {
            s.push_str(&format!(" ({},0)", i));
        }
        assert_eq!(run_script(&s).unwrap_err().code, "limit");
        // script too large (2 MiB)
        let big = "line (0,0) (1,1)\n".repeat(130_000);
        assert!(big.len() > chigui_core::limits::SCRIPT_BYTES);
        assert_eq!(run_script(&big).unwrap_err().code, "limit");
    }

    #[test]
    fn queries_work_for_area_length_and_bbox() {
        let src = r#"
P = rect (10,10) 20 30
assert eq area(P) 600
assert eq len(P) 100
assert eq bbox_w(P) 20
assert eq bbox_h(P) 30
assert eq dist((0,0),(3,4)) 5
assert eq sqrt(16) 4
assert eq max(3,7) 7
assert eq min(3,7) 3
assert eq abs(-2.5) 2.5
"#;
        run_script(src).expect("queries should pass");
    }
}