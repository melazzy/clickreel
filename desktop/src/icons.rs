//! Line icons, drawn on a 16 by 16 grid so they stay sharp at any size.

use crate::model::Action;
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, pos2, vec2};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Click,
    Drag,
    Scroll,
    Key,
    Wait,
    Up,
    Down,
    Copy,
    Delete,
    Settings,
    Chevron,
}

impl Icon {
    pub fn of(a: &Action) -> Icon {
        match a {
            Action::Click { .. } => Icon::Click,
            Action::Drag { .. } => Icon::Drag,
            Action::Scroll { .. } => Icon::Scroll,
            Action::Key { .. } => Icon::Key,
            Action::Wait => Icon::Wait,
        }
    }

    pub fn paint(self, paint: &Painter, rect: Rect, color: Color32) {
        let k = rect.width() / 16.0;
        let at = |x: f32, y: f32| pos2(rect.left() + x * k, rect.top() + y * k);
        let pen = Stroke::new((1.5 * k).max(1.2), color);
        let path = |points: &[(f32, f32)]| {
            let points: Vec<Pos2> = points.iter().map(|(x, y)| at(*x, *y)).collect();
            // Round ends, which lines don't have by themselves.
            for end in [points[0], points[points.len() - 1]] {
                paint.circle_filled(end, pen.width / 2.0, color);
            }
            paint.add(Shape::line(points, pen));
        };
        let frame = |x: f32, y: f32, w: f32, h: f32, r: f32| {
            paint.rect_stroke(Rect::from_min_size(at(x, y), vec2(w, h) * k), r * k, pen, StrokeKind::Middle);
        };
        match self {
            Icon::Click => {
                let arrow = [(6.0, 6.0), (14.0, 9.0), (10.4, 10.4), (9.0, 14.0), (6.0, 6.0)];
                path(&arrow);
                path(&[(5.5, 1.5), (5.8, 3.0)]);
                path(&[(1.5, 5.5), (3.0, 5.8)]);
                path(&[(2.4, 2.4), (3.6, 3.6)]);
            }
            Icon::Drag => {
                paint.circle_stroke(at(3.5, 12.5), 2.0 * k, pen);
                path(&[(5.4, 10.6), (13.2, 2.8)]);
                path(&[(8.2, 2.6), (13.4, 2.6), (13.4, 7.8)]);
            }
            Icon::Scroll => {
                frame(4.5, 1.5, 7.0, 13.0, 3.5);
                path(&[(8.0, 4.6), (8.0, 7.4)]);
            }
            Icon::Key => {
                frame(1.8, 1.8, 12.4, 12.4, 3.0);
                path(&[(5.2, 10.6), (10.8, 10.6)]);
            }
            Icon::Wait => {
                paint.circle_stroke(at(8.0, 8.0), 6.3 * k, pen);
                path(&[(8.0, 4.6), (8.0, 8.2), (10.4, 9.8)]);
            }
            Icon::Up => {
                path(&[(8.0, 13.0), (8.0, 3.2)]);
                path(&[(4.0, 7.0), (8.0, 3.0), (12.0, 7.0)]);
            }
            Icon::Down => {
                path(&[(8.0, 3.0), (8.0, 12.8)]);
                path(&[(4.0, 9.0), (8.0, 13.0), (12.0, 9.0)]);
            }
            Icon::Copy => {
                frame(5.5, 5.5, 8.3, 8.3, 2.0);
                path(&[(3.2, 10.4), (2.2, 9.6), (2.2, 3.4), (3.4, 2.2), (9.6, 2.2), (10.4, 3.2)]);
            }
            Icon::Delete => {
                path(&[(2.5, 4.2), (13.5, 4.2)]);
                path(&[(6.0, 4.0), (6.4, 2.0), (9.6, 2.0), (10.0, 4.0)]);
                path(&[(4.0, 4.4), (4.7, 13.8), (11.3, 13.8), (12.0, 4.4)]);
            }
            // Two sliders: clearer than a cog at this size.
            Icon::Settings => {
                path(&[(2.0, 5.0), (7.6, 5.0)]);
                paint.circle_stroke(at(10.0, 5.0), 2.1 * k, pen);
                path(&[(12.4, 5.0), (14.0, 5.0)]);
                path(&[(2.0, 11.0), (3.6, 11.0)]);
                paint.circle_stroke(at(6.0, 11.0), 2.1 * k, pen);
                path(&[(8.4, 11.0), (14.0, 11.0)]);
            }
            Icon::Chevron => path(&[(3.5, 6.0), (8.0, 10.5), (12.5, 6.0)]),
        }
    }
}
