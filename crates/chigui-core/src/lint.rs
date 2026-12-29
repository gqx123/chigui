//! Deterministic craftsmanship lint for a 2D drawing.

use crate::doc::Drawing;
use crate::entity::Geom;

pub fn lint_drawing(d: &Drawing) -> Vec<String> {
    let mut out = Vec::new();
    // Unused layers.
    let mut used = std::collections::BTreeSet::new();
    for it in &d.items {
        used.insert(it.ent.layer.clone());
        if let Geom::Insert { block, .. } = &it.ent.geom {
            if let Some(b) = d.blocks.get(block) {
                for be in &b.items {
                    used.insert(be.layer.clone());
                }
            }
        }
    }
    for name in d.layers.keys() {
        if name != "0" && !used.contains(name) {
            out.push(format!("lint[unused_layer]: layer '{name}' is declared but never used"));
        }
    }
    // Tiny text, duplicate geometry.
    for (i, it) in d.items.iter().enumerate() {
        let label = if it.name.is_empty() { format!("#{i}") } else { it.name.clone() };
        if let Geom::Text { height, text, .. } = &it.ent.geom {
            if *height < 1.5 {
                out.push(format!(
                    "lint[tiny_text]: {label} text '{text}' height {} mm is below 1.5 mm",
                    crate::geom::fmt_num(*height)
                ));
            }
        }
        for other in d.items.iter().skip(i + 1) {
            if it.ent == other.ent {
                out.push(format!("lint[duplicate]: {label} duplicates another entity"));
                break;
            }
        }
    }
    out
}