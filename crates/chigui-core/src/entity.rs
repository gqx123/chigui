//! 2D entities and their affine operations.

use crate::geom::{BBox, Pt};
use crate::style::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HAlign {
    Left,
    Center,
    Middle,
    Right,
}

impl HAlign {
    pub fn parse(s: &str) -> Option<HAlign> {
        match s.trim().to_ascii_lowercase().as_str() {
            "left" | "l" => Some(HAlign::Left),
            "center" | "centre" | "c" => Some(HAlign::Center),
            "middle" | "m" => Some(HAlign::Middle),
            "right" | "r" => Some(HAlign::Right),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hatch {
    /// Outer loop first; further loops are holes (even-odd fill).
    pub loops: Vec<Vec<Pt>>,
    pub pattern: String,
    pub scale: f64,
    pub angle: f64,
    pub solid: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DimKind {
    Horizontal,
    Vertical,
    Aligned,
    Rotated(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LinearDim {
    pub a: Pt,
    pub b: Pt,
    pub offset: f64,
    pub kind: DimKind,
    pub text: Option<String>,
    pub expect: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RadialKind {
    Radius,
    Diameter,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RadialDim {
    pub center: Pt,
    pub r: f64,
    pub angle: f64,
    pub kind: RadialKind,
    pub text: Option<String>,
    pub expect: Option<f64>,
    /// Optional callout mode: the dimension becomes a leader that starts with an
    /// arrow on the circle, runs radially out to `leader` (elbow, placed in blank
    /// space) and continues as a horizontal shoulder carrying the text.
    pub leader: Option<Pt>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Geom {
    Point {
        at: Pt,
    },
    Line {
        a: Pt,
        b: Pt,
    },
    Polyline {
        pts: Vec<Pt>,
        closed: bool,
    },
    Rect {
        at: Pt,
        w: f64,
        h: f64,
    },
    Circle {
        center: Pt,
        r: f64,
    },
    Arc {
        center: Pt,
        r: f64,
        start: f64,
        end: f64,
    },
    Solid {
        pts: Vec<Pt>,
    },
    Hatch(Hatch),
    Text {
        text: String,
        at: Pt,
        height: f64,
        rot: f64,
        align: HAlign,
    },
    LinearDim(LinearDim),
    RadialDim(RadialDim),
    Leader {
        pts: Vec<Pt>,
        text: String,
        height: f64,
    },
    Insert {
        block: String,
        at: Pt,
        rot: f64,
        scale: f64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub geom: Geom,
    pub layer: String,
    pub color: Option<Color>,
    pub linetype: Option<String>,
    pub lw: Option<f64>,
    /// Text style for Text, DimStyle for dimensions.
    pub style: Option<String>,
}

impl Entity {
    pub fn new(geom: Geom) -> Entity {
        Entity {
            geom,
            layer: "0".into(),
            color: None,
            linetype: None,
            lw: None,
            style: None,
        }
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        let d = Pt::new(dx, dy);
        match &mut self.geom {
            Geom::Point { at } => *at = at.add(d),
            Geom::Line { a, b } => {
                *a = a.add(d);
                *b = b.add(d);
            }
            Geom::Polyline { pts, .. } => pts.iter_mut().for_each(|p| *p = p.add(d)),
            Geom::Rect { at, .. } => *at = at.add(d),
            Geom::Circle { center, .. } => *center = center.add(d),
            Geom::Arc { center, .. } => *center = center.add(d),
            Geom::Solid { pts } => pts.iter_mut().for_each(|p| *p = p.add(d)),
            Geom::Hatch(h) => h.loops.iter_mut().for_each(|l| l.iter_mut().for_each(|p| *p = p.add(d))),
            Geom::Text { at, .. } => *at = at.add(d),
            Geom::LinearDim(dm) => {
                dm.a = dm.a.add(d);
                dm.b = dm.b.add(d);
            }
            Geom::RadialDim(rd) => {
                rd.center = rd.center.add(d);
                if let Some(l) = &mut rd.leader {
                    *l = l.add(d);
                }
            }
            Geom::Leader { pts, .. } => pts.iter_mut().for_each(|p| *p = p.add(d)),
            Geom::Insert { at, .. } => *at = at.add(d),
        }
    }

    pub fn rotate(&mut self, pivot: Pt, deg: f64) {
        let map = |p: Pt| p.rot(pivot, deg);
        let rot_text = |rot: &mut f64| *rot += deg;
        match &mut self.geom {
            Geom::Point { at } => *at = map(*at),
            Geom::Line { a, b } => {
                *a = map(*a);
                *b = map(*b);
            }
            Geom::Polyline { pts, .. } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Rect { at, w, h } => {
                let old = *at;
                let p = map(old);
                let (ow, oh) = (*w, *h);
                let degn = ((deg % 360.0) + 360.0) % 360.0;
                let (nw, nh) = if (degn - 90.0).abs() < 1e-6 || (degn - 270.0).abs() < 1e-6 {
                    (oh, ow)
                } else {
                    (ow, oh)
                };
                *at = p;
                *w = nw;
                *h = nh;
            }
            Geom::Circle { center, .. } => *center = map(*center),
            Geom::Arc { center, start, end, .. } => {
                *center = map(*center);
                *start += deg;
                *end += deg;
            }
            Geom::Solid { pts } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Hatch(h) => h.loops.iter_mut().for_each(|l| l.iter_mut().for_each(|p| *p = map(*p))),
            Geom::Text { at, rot, .. } => {
                *at = map(*at);
                rot_text(rot);
            }
            Geom::LinearDim(dm) => {
                // Anchor a point on the old dimension line, rotate it, and rebuild the offset.
                let old_off = dm.offset;
                dm.a = map(dm.a);
                dm.b = map(dm.b);
                let degn = ((deg % 360.0) + 360.0) % 360.0;
                match dm.kind {
                    DimKind::Horizontal => {
                        if (degn - 90.0).abs() < 1e-6 || (degn - 270.0).abs() < 1e-6 {
                            dm.kind = DimKind::Vertical;
                        }
                    }
                    DimKind::Vertical => {
                        if (degn - 90.0).abs() < 1e-6 || (degn - 270.0).abs() < 1e-6 {
                            dm.kind = DimKind::Horizontal;
                        }
                    }
                    _ => {}
                }
                match dm.kind {
                    DimKind::Horizontal => {
                        // old dimline y relative to old midpoint rotates via anchor transform
                        // approximate: offset stays in rotated coordinate system only for 0/180
                        let anchor = Pt::new((dm.a.x + dm.b.x) * 0.5, (dm.a.y + dm.b.y) * 0.5 + old_off);
                        let moved = map(Pt::new(0.0, old_off));
                        let _ = anchor;
                        dm.offset = moved.y - old_off;
                    }
                    DimKind::Vertical => {
                        let moved = map(Pt::new(old_off, 0.0));
                        dm.offset = moved.x - old_off;
                    }
                    _ => {
                        dm.offset = old_off;
                    }
                }
            }
            Geom::RadialDim(rd) => {
                rd.center = map(rd.center);
                rd.angle += deg;
                if let Some(l) = &mut rd.leader {
                    *l = map(*l);
                }
            }
            Geom::Leader { pts, .. } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Insert { at, rot, .. } => {
                *at = map(*at);
                rot_text(rot);
            }
        }
    }

    pub fn scale(&mut self, pivot: Pt, k: f64) {
        let map = |p: Pt| Pt::new(pivot.x + (p.x - pivot.x) * k, pivot.y + (p.y - pivot.y) * k);
        match &mut self.geom {
            Geom::Point { at } => *at = map(*at),
            Geom::Line { a, b } => {
                *a = map(*a);
                *b = map(*b);
            }
            Geom::Polyline { pts, .. } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Rect { at, w, h } => {
                *at = map(*at);
                *w *= k;
                *h *= k;
            }
            Geom::Circle { center, r } => {
                *center = map(*center);
                *r *= k;
            }
            Geom::Arc { center, r, .. } => {
                *center = map(*center);
                *r *= k;
            }
            Geom::Solid { pts } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Hatch(h) => {
                h.loops.iter_mut().for_each(|l| l.iter_mut().for_each(|p| *p = map(*p)));
                h.scale *= k;
            }
            Geom::Text { at, height, .. } => {
                *at = map(*at);
                *height *= k;
            }
            Geom::LinearDim(dm) => {
                dm.a = map(dm.a);
                dm.b = map(dm.b);
                dm.offset *= k;
            }
            Geom::RadialDim(rd) => {
                rd.center = map(rd.center);
                rd.r *= k;
                if let Some(l) = &mut rd.leader {
                    *l = map(*l);
                }
            }
            Geom::Leader { pts, height, .. } => {
                pts.iter_mut().for_each(|p| *p = map(*p));
                *height *= k;
            }
            Geom::Insert { at, scale, .. } => {
                *at = map(*at);
                *scale *= k;
            }
        }
    }

    /// Mirror about the X axis (axis="x": y -> -y) or Y axis (axis="y": x -> -x).
    pub fn mirror(&mut self, axis: &str) {
        let flip_x = axis == "y";
        let flip_y = axis == "x";
        let map = |p: Pt| Pt::new(if flip_x { -p.x } else { p.x }, if flip_y { -p.y } else { p.y });
        let fix_arc = |start: &mut f64, end: &mut f64| {
            let s = *start;
            let e = *end;
            if flip_y {
                // across X axis: angle -> -angle
                let ns = 360.0 - e;
                let ne = 360.0 - s;
                *start = ns;
                *end = ne;
            } else if flip_x {
                // across Y axis: angle -> 180 - angle
                let ns = 180.0 - e;
                let ne = 180.0 - s;
                *start = ns;
                *end = ne;
            }
        };
        match &mut self.geom {
            Geom::Point { at } => *at = map(*at),
            Geom::Line { a, b } => {
                *a = map(*a);
                *b = map(*b);
            }
            Geom::Polyline { pts, .. } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Rect { at, w, h } => {
                let mut min = map(*at);
                let mut max = map(Pt::new(at.x + *w, at.y + *h));
                let x0 = min.x.min(max.x);
                let y0 = min.y.min(max.y);
                *at = Pt::new(x0, y0);
                min = *at;
                max = Pt::new(x0 + *w, y0 + *h);
                *w = max.x - min.x;
                *h = max.y - min.y;
            }
            Geom::Circle { center, .. } => *center = map(*center),
            Geom::Arc { center, start, end, .. } => {
                *center = map(*center);
                fix_arc(start, end);
            }
            Geom::Solid { pts } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Hatch(h) => h.loops.iter_mut().for_each(|l| l.iter_mut().for_each(|p| *p = map(*p))),
            Geom::Text { at, rot, .. } => {
                *at = map(*at);
                if flip_x {
                    *rot = 180.0 - *rot;
                } else if flip_y {
                    *rot = -*rot;
                }
            }
            Geom::LinearDim(dm) => {
                dm.a = map(dm.a);
                dm.b = map(dm.b);
                if flip_y {
                    dm.offset = -dm.offset;
                } else if flip_x {
                    dm.offset = -dm.offset;
                }
            }
            Geom::RadialDim(rd) => {
                rd.center = map(rd.center);
                rd.angle = if flip_y { -rd.angle } else { 180.0 - rd.angle };
                if let Some(l) = &mut rd.leader {
                    *l = map(*l);
                }
            }
            Geom::Leader { pts, .. } => pts.iter_mut().for_each(|p| *p = map(*p)),
            Geom::Insert { at, rot, .. } => {
                *at = map(*at);
                if flip_x {
                    *rot = 180.0 - *rot;
                } else if flip_y {
                    *rot = -*rot;
                }
            }
        }
    }

    /// Local bounding box (dimensions excluded — they need the drawing styles).
    pub fn own_bbox(&self) -> Option<BBox> {
        let mut b = BBox::empty();
        match &self.geom {
            Geom::Point { at } => b.add_pt(*at),
            Geom::Line { a, b: bb } => {
                b.add_pt(*a);
                b.add_pt(*bb);
            }
            Geom::Polyline { pts, .. } | Geom::Solid { pts } => pts.iter().for_each(|p| b.add_pt(*p)),
            Geom::Rect { at, w, h } => {
                b.add_pt(*at);
                b.add_pt(Pt::new(at.x + w.abs(), at.y + h.abs()));
            }
            Geom::Circle { center, r } => {
                b.add_pt(Pt::new(center.x - r, center.y - r));
                b.add_pt(Pt::new(center.x + r, center.y + r));
            }
            Geom::Arc { center, r, start, end } => arc_bbox(*center, *r, *start, *end).add_to(&mut b),
            Geom::Hatch(h) => h.loops.iter().flatten().for_each(|p| b.add_pt(*p)),
            Geom::Text { at, text, height, align, .. } => {
                let est = text.chars().count() as f64 * height * 0.62;
                let x0 = match align {
                    HAlign::Left => at.x,
                    HAlign::Center | HAlign::Middle => at.x - est * 0.5,
                    HAlign::Right => at.x - est,
                };
                b.add_pt(Pt::new(x0, at.y));
                b.add_pt(Pt::new(x0 + est, at.y + height));
            }
            Geom::LinearDim(d) => {
                b.add_pt(d.a);
                b.add_pt(d.b);
            }
            Geom::RadialDim(d) => {
                b.add_pt(Pt::new(d.center.x - d.r, d.center.y - d.r));
                b.add_pt(Pt::new(d.center.x + d.r, d.center.y + d.r));
                if let Some(l) = d.leader {
                    b.add_pt(l);
                }
            }
            Geom::Leader { pts, .. } => pts.iter().for_each(|p| b.add_pt(*p)),
            Geom::Insert { at, .. } => b.add_pt(*at),
        }
        if b.is_empty() {
            None
        } else {
            Some(b)
        }
    }
}

pub fn arc_bbox(center: Pt, r: f64, start: f64, end: f64) -> BBox {
    let mut b = BBox::empty();
    let sweep = {
        let mut s = end - start;
        while s <= 0.0 {
            s += 360.0;
        }
        while s > 360.0 {
            s -= 360.0;
        }
        s
    };
    let mut check = |deg: f64| {
        let mut d = deg - start;
        while d < 0.0 {
            d += 360.0;
        }
        if d <= sweep + 1e-9 {
            let a = deg.to_radians();
            b.add_pt(Pt::new(center.x + r * a.cos(), center.y + r * a.sin()));
        }
    };
    for k in [0.0, 90.0, 180.0, 270.0] {
        check(k);
    }
    let a0 = start.to_radians();
    let a1 = end.to_radians();
    b.add_pt(Pt::new(center.x + r * a0.cos(), center.y + r * a0.sin()));
    b.add_pt(Pt::new(center.x + r * a1.cos(), center.y + r * a1.sin()));
    b
}

impl BBox {
    pub fn add_to(&self, b: &mut BBox) {
        if !self.is_empty() {
            b.add_pt(self.min);
            b.add_pt(self.max);
        }
    }
}