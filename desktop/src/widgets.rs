//! Small controls used across the window.

use crate::model::{MAX_MS, Point};
use crate::platform::Screen;
use crate::theme::{palette, semibold};
use egui::{Align2, DragValue, Response, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};

/// "250 ms", "2 s", "1.5 min", "2 h".
pub fn say_ms(ms: u64) -> String {
    let (n, unit) = split(ms);
    let t = format!("{n:.3}");
    format!("{} {unit}", t.trim_end_matches('0').trim_end_matches('.'))
}
fn split(ms: u64) -> (f64, &'static str) {
    match ms {
        0..1000 => (ms as f64, "ms"),
        1000..60_000 => (ms as f64 / 1e3, "s"),
        // Odd lengths read better in seconds than as "1.018 min".
        _ if ms % 6000 != 0 && ms < 3_600_000 => (ms as f64 / 1e3, "s"),
        60_000..3_600_000 => (ms as f64 / 6e4, "min"),
        _ => (ms as f64 / 3.6e6, "h"),
    }
}

/// Reads what someone typed. A bare number keeps the unit that was showing.
fn read_ms(text: &str, showing: u64) -> Option<f64> {
    let t = text.trim().to_lowercase().replace(',', ".");
    let cut = t.find(|c: char| c.is_alphabetic()).unwrap_or(t.len());
    let n: f64 = t[..cut].trim().parse().ok()?;
    let unit = if cut == t.len() { split(showing).1 } else { &t[cut..] };
    Some(n * match unit {
        "ms" => 1.0,
        "s" | "sec" | "secs" | "second" | "seconds" => 1e3,
        "m" | "min" | "mins" | "minute" | "minutes" => 6e4,
        "h" | "hr" | "hour" | "hours" => 3.6e6,
        _ => return None,
    })
}

/// A length of time that can be typed with its unit or dragged.
pub fn time(ui: &mut Ui, ms: &mut u64, least: u64) -> Response {
    let showing = *ms;
    let speed = (*ms as f64 * 0.01).clamp(0.5, 5000.0);
    ui.add_sized(
        vec2(84.0, 28.0),
        DragValue::new(ms)
            .range(least..=MAX_MS)
            .speed(speed)
            .update_while_editing(false)
            .custom_formatter(|n, _| say_ms(n as u64))
            .custom_parser(move |t| read_ms(t, showing)),
    )
    .on_hover_text("Drag, or click and type a time such as 250 ms, 2 s or 1.5 min")
}

pub fn count<N: egui::emath::Numeric>(ui: &mut Ui, n: &mut N, range: std::ops::RangeInclusive<N>, unit: &str) -> Response {
    ui.add_sized(
        vec2(84.0, 28.0),
        DragValue::new(n).range(range).speed(0.2).update_while_editing(false).suffix(unit.to_string()),
    )
}

/// A checkbox with an outline, so an empty one is easy to see.
pub fn check(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    ui.scope(|ui| {
        let line = palette(ui).muted.gamma_multiply(0.7);
        ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, line);
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0, line);
        ui.checkbox(on, label)
    })
    .inner
}

/// A checkbox that shows its value only when it is on.
pub fn limit(ui: &mut Ui, label: &str, v: &mut Option<u64>, default: u64, field: impl FnOnce(&mut Ui, &mut u64)) {
    ui.horizontal(|ui| {
        let mut on = v.is_some();
        if check(ui, &mut on, label).changed() {
            *v = on.then_some(default);
        }
        if let Some(v) = v {
            field(ui, v);
        }
    });
}

/// Side-by-side choices, for a handful of options.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, v: &mut T, options: &[(T, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (o, label) in options {
            let on = *v == *o;
            let p = palette(ui);
            let b = if on {
                let text = RichText::new(*label).color(p.accent);
                egui::Button::new(text).fill(p.tint).stroke(Stroke::new(1.0, p.accent))
            } else {
                egui::Button::new(*label)
            };
            if ui.add(b.min_size(vec2(0.0, 28.0))).clicked() {
                *v = *o;
            }
        }
    });
}

pub fn row<R>(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(112.0, 28.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(112.0);
            ui.label(RichText::new(label).color(palette(ui).muted));
        });
        add(ui)
    })
    .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(15.0)));
}
pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text).small().color(palette(ui).muted)).wrap());
}

/// One marker on the map.
pub struct Pin {
    pub step: usize,
    pub at: Point,
    pub to: Option<Point>,
    pub on: bool,
}

/// The screens to scale, with the steps numbered in the order they happen.
/// Returns the step that was clicked.
pub fn map(ui: &mut Ui, screens: &[Screen], pins: &[Pin], selected: Option<usize>, live: Option<usize>, h: f32) -> Option<usize> {
    let p = palette(ui);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    let (l, t) = (screens.iter().map(|s| s.x).min()?, screens.iter().map(|s| s.y).min()?);
    let (r, b) = (screens.iter().map(|s| s.x + s.w).max()?, screens.iter().map(|s| s.y + s.h).max()?);
    let k = (rect.width() / (r - l).max(1) as f32).min(rect.height() / (b - t).max(1) as f32);
    let size = vec2((r - l) as f32 * k, (b - t) as f32 * k);
    let o = egui::Rect::from_center_size(rect.center(), size).min;
    let place = |q: Point| pos2(o.x + (q.x - l) as f32 * k, o.y + (q.y - t) as f32 * k);
    let paint = ui.painter_at(rect.expand(2.0));
    for s in screens {
        let a = place(Point { x: s.x, y: s.y });
        let area = egui::Rect::from_min_size(a, vec2(s.w as f32 * k, s.h as f32 * k)).shrink(1.0);
        paint.rect(area, 5.0, p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
    }
    let shown: Vec<&Pin> = pins.iter().filter(|p| p.on).collect();
    for w in shown.windows(2) {
        let a = place(w[0].to.unwrap_or(w[0].at));
        paint.line_segment([a, place(w[1].at)], Stroke::new(1.0, p.muted.gamma_multiply(0.6)));
    }
    let mut hit = None;
    for pin in &shown {
        let c = place(pin.at);
        let lit = live.map_or(selected == Some(pin.step), |l| l == pin.step);
        let (fill, ink) = if lit { (p.accent, p.on_accent) } else { (p.hover, p.text) };
        if let Some(to) = pin.to {
            let (end, line) = (place(to), Stroke::new(2.0, if lit { p.accent } else { p.muted }));
            let back = (c - end).normalized() * 8.0;
            paint.line_segment([c, end], line);
            for turn in [0.5, -0.5] {
                paint.line_segment([end, end + egui::emath::Rot2::from_angle(turn) * back], line);
            }
        }
        paint.circle(c, 9.0, fill, Stroke::new(1.5, p.bg));
        paint.text(c, Align2::CENTER_CENTER, pin.step + 1, semibold(11.0), ink);
        if resp.interact_pointer_pos().is_some_and(|m| m.distance(c) < 12.0) {
            hit = Some(pin.step);
        }
    }
    if shown.is_empty() {
        paint.text(rect.center(), Align2::CENTER_CENTER, "Positions show up here", semibold(13.0), p.muted);
    }
    resp.clicked().then_some(hit).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_read_back_as_written() {
        for ms in [0, 1, 250, 999, 1000, 1500, 59_999, 60_000, 61_018, 90_000, 3_600_000, 5_400_000] {
            assert_eq!(read_ms(&say_ms(ms), 0).unwrap().round() as u64, ms, "{}", say_ms(ms));
        }
    }
    #[test]
    fn bare_numbers_keep_the_unit() {
        assert_eq!(read_ms("3", 2000), Some(3000.0));
        assert_eq!(read_ms("3", 200), Some(3.0));
        assert_eq!(read_ms("1,5 s", 200), Some(1500.0));
        assert_eq!(read_ms("soon", 200), None);
    }
}
