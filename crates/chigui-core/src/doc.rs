//! Drawing document, blocks, sheets, and transactional sessions.

use crate::dim::{linear_graphics, radial_graphics};
use crate::entity::{Entity, Geom};
use crate::geom::{BBox, Pt};
use crate::style::{builtin_linetypes, Color, DimStyle, Layer, TextStyle};
use crate::units::Unit;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diag {
    pub code: String,
    pub msg: String,
}

impl Diag {
    pub fn new(code: &str, msg: impl Into<String>) -> Diag {
        Diag {
            code: code.to_string(),
            msg: msg.into(),
        }
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.msg)
    }
}

impl std::error::Error for Diag {}

pub type DResult<T> = std::result::Result<T, Diag>;

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub ent: Entity,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub name: String,
    pub base: Pt,
    pub items: Vec<Entity>,
}

#[derive(Clone, Debug)]
pub struct Sheet {
    pub preset: String,
    pub width: f64,
    pub height: f64,
    /// Denominator N of scale 1:N (paper mm = model mm / N).
    pub scale_den: f64,
    pub margin: f64,
    pub title: BTreeMap<String, String>,
}

pub fn sheet_size(preset: &str, landscape: bool) -> Option<(f64, f64)> {
    let (w, h) = match preset.trim().to_ascii_uppercase().as_str() {
        "A4" => (210.0, 297.0),
        "A3" => (297.0, 420.0),
        "A2" => (420.0, 594.0),
        "A1" => (594.0, 841.0),
        "A0" => (841.0, 1189.0),
        _ => return None,
    };
    if landscape {
        Some((h, w))
    } else {
        Some((w, h))
    }
}

impl Sheet {
    pub fn new(preset: &str, landscape: bool, scale_den: f64, title: BTreeMap<String, String>) -> DResult<Sheet> {
        let (width, height) = sheet_size(preset, landscape)
            .ok_or_else(|| Diag::new("sheet", format!("unknown sheet preset '{preset}' (use A0..A4)")))?;
        if scale_den <= 0.0 || !scale_den.is_finite() {
            return Err(Diag::new("sheet", "sheet scale must be > 0"));
        }
        Ok(Sheet {
            preset: preset.to_ascii_uppercase(),
            width,
            height,
            scale_den,
            margin: 10.0,
            title,
        })
    }

    /// Inner drawing area above the title block: (x0, y0, x1, y1) in paper mm.
    pub fn draw_area(&self) -> (f64, f64, f64, f64) {
        let m = self.margin;
        let tb_h = 32.0;
        (m, m + tb_h, self.width - m, self.height - m)
    }
}

#[derive(Clone, Debug)]
pub struct Drawing {
    pub units: Unit,
    pub layers: BTreeMap<String, Layer>,
    pub linetypes: BTreeMap<String, crate::style::Linetype>,
    pub text_styles: BTreeMap<String, TextStyle>,
    pub dim_styles: BTreeMap<String, DimStyle>,
    pub blocks: BTreeMap<String, Block>,
    pub items: Vec<Item>,
    pub sheets: Vec<Sheet>,
    pub current_layer: String,
    pub current_text_style: String,
    pub current_dim_style: String,
}

impl Default for Drawing {
    fn default() -> Self {
        Drawing::new(Unit::Mm)
    }
}

impl Drawing {
    pub fn new(unit: Unit) -> Drawing {
        let mut layers = BTreeMap::new();
        layers.insert("0".into(), Layer::new("0"));
        let mut text_styles = BTreeMap::new();
        text_styles.insert("STANDARD".into(), TextStyle::standard());
        text_styles.insert("CJK".into(), TextStyle::cjk());
        let mut dim_styles = BTreeMap::new();
        dim_styles.insert("STANDARD".into(), DimStyle::standard());
        Drawing {
            units: unit,
            layers,
            linetypes: builtin_linetypes(Unit::Mm),
            text_styles,
            dim_styles,
            blocks: BTreeMap::new(),
            items: Vec::new(),
            sheets: Vec::new(),
            current_layer: "0".into(),
            current_text_style: "STANDARD".into(),
            current_dim_style: "STANDARD".into(),
        }
    }

    pub fn layer_defined(&self, name: &str) -> bool {
        self.layers.contains_key(name)
    }

    pub fn define_layer(&mut self, layer: Layer) {
        self.layers.insert(layer.name.clone(), layer);
    }

    /// Add or replace a named item. Layer must exist.
    pub fn add_item(&mut self, name: Option<&str>, ent: Entity) -> DResult<()> {
        if !self.layers.contains_key(&ent.layer) {
            return Err(Diag::new(
                "undefined_layer",
                format!("layer '{}' is not defined (declare it with layer(...))", ent.layer),
            ));
        }
        let name = name.unwrap_or("").to_string();
        if name.chars().count() > crate::limits::NAME_LENGTH {
            return Err(Diag::new(
                "limit",
                format!("name exceeds {} characters", crate::limits::NAME_LENGTH),
            ));
        }
        crate::limits::check_entity(&ent)?;
        if !name.is_empty() {
            if let Some(it) = self.items.iter_mut().find(|i| i.name == name) {
                it.ent = ent;
                return Ok(());
            }
        }
        if self.items.len() >= crate::limits::ITEMS {
            return Err(Diag::new(
                "limit",
                format!("drawing exceeds {} items", crate::limits::ITEMS),
            ));
        }
        self.items.push(Item { name, ent });
        Ok(())
    }

    pub fn remove_named(&mut self, name: &str) -> bool {
        let n0 = self.items.len();
        self.items.retain(|i| i.name != name);
        n0 != self.items.len()
    }

    pub fn entity(&self, name: &str) -> Option<&Entity> {
        self.items.iter().find(|i| i.name == name).map(|i| &i.ent)
    }

    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheets.last()
    }

    /// Resolve the dim style for an entity.
    pub fn dim_style_for(&self, e: &Entity) -> &DimStyle {
        e.style
            .as_deref()
            .and_then(|s| self.dim_styles.get(s))
            .or_else(|| self.dim_styles.get(&self.current_dim_style))
            .or_else(|| self.dim_styles.get("STANDARD"))
            .expect("STANDARD dim style always exists")
    }

    pub fn text_style_for(&self, e: &Entity) -> &TextStyle {
        e.style
            .as_deref()
            .and_then(|s| self.text_styles.get(s))
            .or_else(|| self.text_styles.get(&self.current_text_style))
            .or_else(|| self.text_styles.get("STANDARD"))
            .expect("STANDARD text style always exists")
    }

    pub fn layer_color(&self, e: &Entity) -> Color {
        if let Some(c) = e.color {
            return c;
        }
        self.layers.get(&e.layer).map(|l| l.color).unwrap_or(Color::BLACK)
    }

    pub fn layer_lw(&self, e: &Entity) -> f64 {
        e.lw.or_else(|| self.layers.get(&e.layer).map(|l| l.lw)).unwrap_or(0.25)
    }

    pub fn layer_linetype(&self, e: &Entity) -> String {
        e.linetype
            .clone()
            .or_else(|| self.layers.get(&e.layer).map(|l| l.linetype.clone()))
            .unwrap_or_else(|| "CONTINUOUS".into())
    }

    /// Bounding box of an entity, including generated dimension graphics and block inserts.
    pub fn entity_bbox(&self, e: &Entity, depth: usize) -> Option<BBox> {
        self.entity_bbox_xy(e, depth, Pt::new(0.0, 0.0))
    }

    fn entity_bbox_xy(&self, e: &Entity, depth: usize, off: Pt) -> Option<BBox> {
        let shift = |mut b: BBox| -> BBox {
            b.min = b.min.add(off);
            b.max = b.max.add(off);
            b
        };
        match &e.geom {
            Geom::LinearDim(dm) => {
                let g = linear_graphics(dm, self.dim_style_for(e), self.units);
                let mut b = BBox::empty();
                for (p, q) in &g.lines {
                    b.add_pt(*p);
                    b.add_pt(*q);
                }
                for tri in &g.arrows {
                    for p in tri {
                        b.add_pt(*p);
                    }
                }
                let est = g.text.chars().count() as f64 * g.text_h * 0.62;
                let cx = g.text_pos.x;
                let cy = g.text_pos.y;
                b.add_pt(Pt::new(cx - est * 0.5, cy - g.text_h));
                b.add_pt(Pt::new(cx + est * 0.5, cy + g.text_h));
                Some(shift(b))
            }
            Geom::RadialDim(rd) => {
                let g = radial_graphics(rd, self.dim_style_for(e), self.units);
                let mut b = BBox::empty();
                for (p, q) in &g.lines {
                    b.add_pt(*p);
                    b.add_pt(*q);
                }
                for tri in &g.arrows {
                    for p in tri {
                        b.add_pt(*p);
                    }
                }
                let est = g.text.chars().count() as f64 * g.text_h * 0.62;
                b.add_pt(Pt::new(g.text_pos.x - est * 0.5, g.text_pos.y - g.text_h * 0.5));
                b.add_pt(Pt::new(g.text_pos.x + est * 0.5, g.text_pos.y + g.text_h * 0.5));
                Some(shift(b))
            }
            Geom::Leader { pts, text, height } => {
                let mut b = BBox::empty();
                for p in pts {
                    b.add_pt(*p);
                }
                if let Some(last) = pts.last() {
                    let est = text.chars().count() as f64 * height * 0.62;
                    b.add_pt(Pt::new(last.x + est, last.y + height));
                }
                Some(shift(b))
            }
            Geom::Insert { block, at, rot, scale } => {
                if depth > 8 {
                    return Some(BBox {
                        min: at.add(off),
                        max: at.add(off),
                    });
                }
                let blk = self.blocks.get(block)?;
                let mut b = BBox::empty();
                for it in &blk.items {
                    let mut c = it.clone();
                    if (*scale - 1.0).abs() > 1e-12 {
                        c.scale(Pt::new(0.0, 0.0), *scale);
                    }
                    if rot.abs() > 1e-12 {
                        c.rotate(Pt::new(0.0, 0.0), *rot);
                    }
                    let base = at.add(off).sub(blk.base.mul(*scale).rot(Pt::new(0.0, 0.0), *rot));
                    c.translate(base.x, base.y);
                    if let Some(cb) = self.entity_bbox_xy(&c, depth + 1, Pt::new(0.0, 0.0)) {
                        b.add_bbox(cb);
                    }
                }
                if b.is_empty() {
                    Some(BBox {
                        min: at.add(off),
                        max: at.add(off),
                    })
                } else {
                    Some(b)
                }
            }
            _ => e.own_bbox().map(|b| shift(b)),
        }
    }

    pub fn bbox(&self) -> BBox {
        let mut b = BBox::empty();
        for it in &self.items {
            if let Some(eb) = self.entity_bbox(&it.ent, 0) {
                b.add_bbox(eb);
            }
        }
        b
    }

    /// Expand an INSERT entity into drawing-space entities (used by SVG and observations).
    pub fn expand_insert(&self, e: &Entity) -> Vec<Entity> {
        let mut out = Vec::new();
        self.expand_insert_into(e, 0, &mut out);
        out
    }

    fn expand_insert_into(&self, e: &Entity, depth: usize, out: &mut Vec<Entity>) {
        if depth > 8 {
            return;
        }
        if let Geom::Insert { block, at, rot, scale } = &e.geom {
            if let Some(blk) = self.blocks.get(block) {
                for it in &blk.items {
                    let mut c = it.clone();
                    // Entity-level style overrides of the INSERT apply to expanded children.
                    if e.color.is_some() {
                        c.color = e.color;
                    }
                    if e.lw.is_some() {
                        c.lw = e.lw;
                    }
                    if e.linetype.is_some() {
                        c.linetype = e.linetype.clone();
                    }
                    if e.layer != "0" {
                        c.layer = e.layer.clone();
                    }
                    if (*scale - 1.0).abs() > 1e-12 {
                        c.scale(Pt::new(0.0, 0.0), *scale);
                    }
                    if rot.abs() > 1e-12 {
                        c.rotate(Pt::new(0.0, 0.0), *rot);
                    }
                    let base = at.sub(blk.base.mul(*scale).rot(Pt::new(0.0, 0.0), *rot));
                    c.translate(base.x, base.y);
                    if matches!(c.geom, Geom::Insert { .. }) {
                        self.expand_insert_into(&c, depth + 1, out);
                    } else {
                        out.push(c);
                    }
                }
            }
        }
    }
}

/// Transactional editing session over a shared immutable drawing.
#[derive(Clone)]
pub struct Session {
    pub drawing: Arc<Drawing>,
    pub checkpoints: BTreeMap<String, Arc<Drawing>>,
    pub history: Vec<Arc<Drawing>>,
    pub warnings: Vec<String>,
    /// When false, `begin_step` does not snapshot the drawing for `undo`.
    /// Whole-drawing snapshots make every edit copy-on-write (O(n) per statement),
    /// so history is only recorded for scripts that actually use `undo`.
    pub track_history: bool,
}

impl Session {
    pub fn new(unit: Unit) -> Session {
        Session {
            drawing: Arc::new(Drawing::new(unit)),
            checkpoints: BTreeMap::new(),
            history: Vec::new(),
            warnings: Vec::new(),
            track_history: true,
        }
    }

    pub fn from_drawing(d: Drawing) -> Session {
        Session {
            drawing: Arc::new(d),
            checkpoints: BTreeMap::new(),
            history: Vec::new(),
            warnings: Vec::new(),
            track_history: true,
        }
    }

    pub fn snapshot(&self) -> Arc<Drawing> {
        Arc::clone(&self.drawing)
    }

    pub fn restore_snapshot(&mut self, snap: Arc<Drawing>) {
        self.drawing = snap;
    }

    pub fn edit(&mut self) -> &mut Drawing {
        Arc::make_mut(&mut self.drawing)
    }

    pub fn begin_step(&mut self) {
        if !self.track_history {
            return;
        }
        self.history.push(Arc::clone(&self.drawing));
        if self.history.len() > 50 {
            self.history.remove(0);
        }
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.history.pop() {
            self.drawing = prev;
            true
        } else {
            false
        }
    }

    pub fn checkpoint(&mut self, tag: &str) {
        self.checkpoints.insert(tag.to_string(), Arc::clone(&self.drawing));
    }

    pub fn rollback(&mut self, tag: &str) -> DResult<()> {
        match self.checkpoints.get(tag) {
            Some(s) => {
                self.drawing = Arc::clone(s);
                Ok(())
            }
            None => Err(Diag::new("rollback", format!("unknown checkpoint '{tag}'"))),
        }
    }
}