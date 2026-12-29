//! Linear model units. Geometry is always stored in millimetres.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Mm,
    Cm,
    M,
    In,
    Ft,
}

impl Unit {
    pub fn parse(s: &str) -> Option<Unit> {
        match s.trim().to_ascii_lowercase().as_str() {
            "mm" => Some(Unit::Mm),
            "cm" => Some(Unit::Cm),
            "m" => Some(Unit::M),
            "in" | "inch" => Some(Unit::In),
            "ft" => Some(Unit::Ft),
            _ => None,
        }
    }

    /// Millimetres per one model unit.
    pub fn factor_mm(self) -> f64 {
        match self {
            Unit::Mm => 1.0,
            Unit::Cm => 10.0,
            Unit::M => 1000.0,
            Unit::In => 25.4,
            Unit::Ft => 304.8,
        }
    }

    pub fn symbol(self) -> &'static str {
        match self {
            Unit::Mm => "mm",
            Unit::Cm => "cm",
            Unit::M => "m",
            Unit::In => "in",
            Unit::Ft => "ft",
        }
    }

    /// DXF `$INSUNITS` code.
    pub fn dxf_insunits(self) -> i32 {
        match self {
            Unit::In => 1,
            Unit::Ft => 2,
            Unit::Mm => 4,
            Unit::Cm => 5,
            Unit::M => 6,
        }
    }
}