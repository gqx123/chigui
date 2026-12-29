//! Layers, linetypes, colours, text and dimension styles.

use crate::units::Unit;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b }
    }
    pub const BLACK: Color = Color::new(0, 0, 0);
    pub const WHITE: Color = Color::new(255, 255, 255);

    /// Nearest AutoCAD Color Index for classic colours, 7 otherwise (true colour used via 420).
    pub fn aci(&self) -> i32 {
        match (self.r, self.g, self.b) {
            (255, 0, 0) => 1,
            (255, 255, 0) => 2,
            (0, 255, 0) => 3,
            (0, 255, 255) => 4,
            (0, 0, 255) => 5,
            (255, 0, 255) => 6,
            (0, 0, 0) | (255, 255, 255) => 7,
            _ => 7,
        }
    }
    pub fn rgb24(&self) -> u32 {
        ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)
    }
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
    pub fn eq_black(&self) -> bool {
        self.r < 30 && self.g < 30 && self.b < 30
    }
}

#[derive(Clone, Debug)]
pub struct Linetype {
    pub name: String,
    pub desc: String,
    /// Dash/gap pattern in mm (positive dash, negative gap). Empty = solid.
    pub pattern: Vec<f64>,
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub name: String,
    pub color: Color,
    pub linetype: String,
    /// Lineweight in mm (DXF stores mm*100).
    pub lw: f64,
    pub visible: bool,
    pub locked: bool,
}

impl Layer {
    pub fn new(name: &str) -> Layer {
        Layer {
            name: name.to_string(),
            color: Color::BLACK,
            linetype: "CONTINUOUS".into(),
            lw: 0.25,
            visible: true,
            locked: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TextStyle {
    pub name: String,
    pub font: String,
    pub width_factor: f64,
    pub oblique: f64,
}

impl TextStyle {
    pub fn standard() -> TextStyle {
        TextStyle {
            name: "STANDARD".into(),
            font: "txt".into(),
            width_factor: 0.75,
            oblique: 0.0,
        }
    }
    pub fn cjk() -> TextStyle {
        TextStyle {
            name: "CJK".into(),
            font: "Microsoft YaHei".into(),
            width_factor: 1.0,
            oblique: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct DimStyle {
    pub name: String,
    pub text_h: f64,
    pub arrow_size: f64,
    pub ext_offset: f64,
    pub ext_overshoot: f64,
    pub text_gap: f64,
    pub decimals: usize,
    pub prefix: String,
    pub suffix: String,
}

impl DimStyle {
    pub fn standard() -> DimStyle {
        DimStyle {
            name: "STANDARD".into(),
            text_h: 3.5,
            arrow_size: 2.5,
            ext_offset: 1.0,
            ext_overshoot: 1.5,
            text_gap: 0.8,
            decimals: 3,
            prefix: String::new(),
            suffix: String::new(),
        }
    }
}

/// Built-in linetypes, all expressed in millimetres.
pub fn builtin_linetypes(unit: Unit) -> BTreeMap<String, Linetype> {
    let f = unit.factor_mm();
    let mut m = BTreeMap::new();
    let mut add = |name: &str, desc: &str, pat: &[f64]| {
        m.insert(
            name.to_string(),
            Linetype {
                name: name.to_string(),
                desc: desc.to_string(),
                pattern: pat.iter().map(|v| v * f).collect(),
            },
        );
    };
    add("CONTINUOUS", "Solid line", &[]);
    add("DASHED", "Dashed __ __ __ __", &[6.0, -3.0]);
    add("HIDDEN", "Hidden __ __ __ __", &[3.0, -1.5]);
    add("CENTER", "Center ____ _ ____ _", &[12.0, -2.0, 2.0, -2.0]);
    add("PHANTOM", "Phantom ____ _ _ ____", &[12.0, -2.0, 2.0, -2.0, 2.0, -2.0]);
    m
}

pub fn linetype_from_name(name: &str, unit: Unit) -> Option<Linetype> {
    let mut m = builtin_linetypes(unit);
    m.remove(&name.to_ascii_uppercase())
}