//! Material 3 Expressive shapes (cookie, clover, flower, burst) for round
//! buttons and badges: the bar's icon items (`bar.icon_shape`) and the
//! side bars' pill items.
//!
//! Each shape is one of gpui-m3's M3 Expressive library shapes
//! ([`gpui_m3::ShapeName`]), painted as a filled path: anti-aliased at any
//! size, in any colour (alpha included), and the same geometry the library
//! draws everywhere else.

use gpui::{Bounds, Pixels, Window, point, px, size};
use mandara_core::ToGpui as _;
use mandara_theme::Color;

/// A Material 3 Expressive shape.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Circle,
    /// Four soft lobes (a four-sided cookie).
    Cookie,
    /// Four round leaves.
    Clover,
    /// Eight round petals.
    Flower,
    /// Twelve small scallops.
    Burst,
}

impl Shape {
    pub const ALL: [Shape; 5] = [Shape::Circle, Shape::Cookie, Shape::Clover, Shape::Flower, Shape::Burst];

    /// The gpui-m3 library shape it draws.
    pub fn name(self) -> gpui_m3::ShapeName {
        use gpui_m3::ShapeName as Name;
        match self {
            Shape::Circle => Name::Circle,
            Shape::Cookie => Name::Cookie4,
            Shape::Clover => Name::Clover4,
            Shape::Flower => Name::Flower,
            Shape::Burst => Name::Burst,
        }
    }

    /// The shape's outline in unit space (`0..=1`, y down), for containment
    /// checks.
    pub fn unit_points(self) -> &'static [(f32, f32)] {
        self.name().unit_points()
    }
}

/// Paints `shape` in `color` centred in `bounds`, as large as its shorter
/// side.
pub fn paint(window: &mut Window, bounds: Bounds<Pixels>, shape: Shape, color: Color) {
    let (w, h) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    let d = w.min(h);
    if d <= 0.0 {
        return;
    }
    let x = f32::from(bounds.origin.x) + (w - d) / 2.0;
    let y = f32::from(bounds.origin.y) + (h - d) / 2.0;
    let square = Bounds::new(point(px(x), px(y)), size(px(d), px(d)));
    gpui_m3::Morph::still(shape.name()).paint(square, color.hsla(), window);
}

/// The shape's outline filling the square at `origin`, `d` across.
#[cfg(test)]
fn points_at(shape: Shape, origin: gpui::Point<Pixels>, d: f32) -> Vec<gpui::Point<Pixels>> {
    gpui_m3::Morph::still(shape.name()).points(Bounds::new(origin, size(px(d), px(d))))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ray cast against an outline.
    fn inside(points: &[(f32, f32)], px: f32, py: f32) -> bool {
        let mut inside = false;
        let mut j = points.len() - 1;
        for i in 0..points.len() {
            let (xi, yi) = points[i];
            let (xj, yj) = points[j];
            if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            j = i;
        }
        inside
    }

    #[test]
    fn every_shape_stays_in_its_square_and_covers_its_middle() {
        for shape in Shape::ALL {
            let points = shape.unit_points();
            assert!(points.len() >= 8, "{shape:?}: an outline");
            for &(x, y) in points {
                assert!((0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y), "{shape:?}: ({x}, {y}) inside the square");
            }
            assert!(inside(points, 0.5, 0.5), "{shape:?}: the middle is filled");
        }
    }

    #[test]
    fn placed_outlines_stay_in_their_square() {
        for shape in Shape::ALL {
            for (x, y, d) in [(10.0, 4.0, 40.0), (0.0, 0.0, 18.5)] {
                for p in points_at(shape, point(px(x), px(y)), d) {
                    let (gx, gy) = (f32::from(p.x), f32::from(p.y));
                    assert!(gx >= x - 1e-2 && gx <= x + d + 1e-2 && gy >= y - 1e-2 && gy <= y + d + 1e-2, "{shape:?}: ({gx}, {gy})");
                }
            }
        }
    }
}
