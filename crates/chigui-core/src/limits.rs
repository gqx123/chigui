//! Hard limits enforced at add-time so the engine stays bounded on hostile or
//! accidentally huge inputs. Values mirror the limits advertised by `chigui spec`.

use crate::doc::{DResult, Diag};
use crate::entity::{Entity, Geom};

pub const SCRIPT_BYTES: usize = 2_097_152; // 2 MiB
pub const ITEMS: usize = 200_000;
pub const POLYLINE_POINTS: usize = 20_000;
pub const NAME_LENGTH: usize = 128;
pub const TEXT_CHARS: usize = 256;
pub const HATCH_LOOPS: usize = 256;

fn limit(msg: String) -> Diag {
    Diag::new("limit", msg)
}

pub fn check_text(text: &str) -> DResult<()> {
    if text.chars().count() > TEXT_CHARS {
        return Err(limit(format!("text exceeds {TEXT_CHARS} characters")));
    }
    Ok(())
}

pub fn check_entity(ent: &Entity) -> DResult<()> {
    match &ent.geom {
        Geom::Polyline { pts, .. } => {
            if pts.len() > POLYLINE_POINTS {
                return Err(limit(format!("polyline exceeds {POLYLINE_POINTS} points")));
            }
        }
        Geom::Solid { pts } => {
            if pts.len() > POLYLINE_POINTS {
                return Err(limit(format!("solid exceeds {POLYLINE_POINTS} points")));
            }
        }
        Geom::Hatch(h) => {
            if h.loops.len() > HATCH_LOOPS {
                return Err(limit(format!("hatch exceeds {HATCH_LOOPS} loops")));
            }
            for l in &h.loops {
                if l.len() > POLYLINE_POINTS {
                    return Err(limit(format!(
                        "hatch loop exceeds {POLYLINE_POINTS} points"
                    )));
                }
            }
        }
        Geom::Text { text, .. } => check_text(text)?,
        Geom::Leader { pts, text, .. } => {
            if pts.len() > POLYLINE_POINTS {
                return Err(limit(format!(
                    "leader exceeds {POLYLINE_POINTS} points"
                )));
            }
            check_text(text)?;
        }
        _ => {}
    }
    Ok(())
}