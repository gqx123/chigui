//! Core 2D drawing kernel for chigui.

pub mod dim;
pub mod doc;
pub mod entity;
pub mod geom;
pub mod hatch;
pub mod lint;
pub mod limits;
pub mod queries;
pub mod style;
pub mod units;
pub mod validate;

pub use doc::{Diag, Drawing, Item, Session};
pub use entity::{DimKind, Entity, Geom, Hatch, HAlign, LinearDim, RadialDim, RadialKind};
pub use geom::{BBox, Pt};
pub use style::{Color, DimStyle, Layer, Linetype, TextStyle};
pub use units::Unit;