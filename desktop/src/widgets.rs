//! Small controls used across the window.

use crate::icons::Icon;
use crate::model::{Button, MAX_MS, Point};
use crate::platform::Screen;
use crate::theme::{palette, semibold};
use egui::{
    Align, Align2, Color32, DragValue, FontId, Layout, Painter, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui,
    Role, WidgetInfo, pos2, vec2,
};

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

/// Height of every ordinary field and button.
pub const H: f32 = 30.0;

/// A length of time that can be typed with its unit or dragged.
pub fn time(ui: &mut Ui, ms: &mut u64, least: u64, w: f32) -> Response {
    time_box(ui, ms, least, vec2(w, H))
}
/// The same in large type, for the one number that matters most.
pub fn big_time(ui: &mut Ui, ms: &mut u64, least: u64, w: f32) -> Response {
    ui.scope(|ui| {
        ui.style_mut().text_styles.insert(egui::TextStyle::Button, semibold(23.0));
        time_box(ui, ms, least, vec2(w, 46.0))
    })
    .inner
}
fn time_box(ui: &mut Ui, ms: &mut u64, least: u64, size: egui::Vec2) -> Response {
    let showing = *ms;
    let speed = (*ms as f64 * 0.01).clamp(0.5, 5000.0);
    ui.add_sized(
        size,
        DragValue::new(ms)
            .range(least..=MAX_MS)
            .speed(speed)
            .update_while_editing(false)
            .custom_formatter(|n, _| say_ms(n as u64))
            .custom_parser(move |t| read_ms(t, showing)),
    )
    .on_hover_text("Drag, or click and type a time such as 250 ms, 2 s or 1.5 min")
}

pub fn count<N: egui::emath::Numeric>(ui: &mut Ui, n: &mut N, range: std::ops::RangeInclusive<N>, unit: &str, w: f32) -> Response {
    ui.add_sized(vec2(w, H), DragValue::new(n).range(range).speed(0.2).update_while_editing(false).suffix(unit.to_string()))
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

/// A checkbox with a value beside it, shown only when it is on.
pub fn limit(ui: &mut Ui, label: &str, v: &mut Option<u64>, default: u64, field: impl FnOnce(&mut Ui, &mut u64)) {
    side_row(
        ui,
        |ui| {
            let mut on = v.is_some();
            if check(ui, &mut on, label).changed() {
                *v = on.then_some(default);
            }
            v
        },
        |ui, v| {
            if let Some(v) = v {
                field(ui, v);
            }
        },
    );
}

/// Something on the left, its value on the right.
pub fn side_row<T>(ui: &mut Ui, left: impl FnOnce(&mut Ui) -> T, right: impl FnOnce(&mut Ui, T)) {
    ui.horizontal(|ui| {
        ui.set_min_height(H);
        let t = left(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| right(ui, t));
    });
}

/// A switch between a handful of options: one track, and a pill that slides to
/// the chosen one. `w` stretches it; 0 fits the words.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, v: &mut T, options: &[(T, &str)], w: f32) {
    let p = palette(ui);
    let font = semibold(13.0);
    let words: Vec<_> =
        options.iter().map(|(_, t)| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::PLACEHOLDER)).collect();
    let natural: f32 = words.iter().map(|g| g.size().x + 20.0).sum::<f32>() + 6.0;
    let extra = ((w - natural) / options.len() as f32).max(0.0);
    let (track, r) = ui.allocate_exact_size(vec2(natural + extra * options.len() as f32, H), Sense::hover());
    ui.painter().rect_filled(track, 8.0, p.field);
    let mut x = track.left() + 3.0;
    let mut spots = vec![];
    for g in &words {
        let wide = g.size().x + 20.0 + extra;
        spots.push(Rect::from_min_size(pos2(x, track.top() + 3.0), vec2(wide, H - 6.0)));
        x += wide;
    }
    let mut hovered = None;
    for (i, (o, label)) in options.iter().enumerate() {
        let hit = ui.interact(spots[i].expand2(vec2(0.0, 3.0)), r.id.with(i), Sense::click());
        if hit.clicked() && *v != *o {
            *v = *o;
            ui.ctx().request_repaint();
        }
        if hit.hovered() {
            hovered = Some(i);
        }
        if hit.has_focus() {
            ui.painter().rect_stroke(spots[i], 6.0, Stroke::new(1.5, p.accent), StrokeKind::Outside);
        }
        let on = *v == *o;
        hit.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, *label));
    }
    let chosen = options.iter().position(|(o, _)| *v == *o).unwrap_or(0);
    let left = ui.ctx().animate_value_with_time(r.id.with("x"), spots[chosen].left() - track.left(), 0.12);
    let wide = ui.ctx().animate_value_with_time(r.id.with("w"), spots[chosen].width(), 0.12);
    let pill = Rect::from_min_size(pos2(track.left() + left, spots[0].top()), vec2(wide, H - 6.0));
    ui.painter().rect_filled(pill, 6.0, p.pill);
    for (i, g) in words.into_iter().enumerate() {
        let ink = if i == chosen || hovered == Some(i) { p.text } else { p.muted };
        ui.painter().galley(spots[i].center() - g.size() / 2.0, g, ink);
    }
}

/// A small caption with its field underneath.
pub fn labelled<R>(ui: &mut Ui, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.label(RichText::new(caption).small().color(palette(ui).muted));
        ui.horizontal(add).inner
    })
    .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(semibold(14.5)));
}
pub fn hint(ui: &mut Ui, text: impl Into<String>) {
    ui.add(egui::Label::new(RichText::new(text).small().color(palette(ui).muted)).wrap());
}

/// Text on one line, cut with an ellipsis if it doesn't fit.
pub fn line(paint: &Painter, at: Pos2, room: f32, text: &str, font: FontId, color: Color32) {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let g = paint.layout_job(job);
    paint.galley(at, g, color);
}

/// A square button with only a picture on it. `name` is the tooltip.
pub fn icon_button(ui: &mut Ui, on: bool, icon: Icon, name: &str) -> Response {
    ui.add_enabled_ui(on, |ui| {
        let p = palette(ui);
        let (rect, r) = ui.allocate_exact_size(vec2(H, H), Sense::click());
        if r.hovered() {
            ui.painter().rect_filled(rect, 7.0, p.hover);
        }
        focus_ring(ui, &r, 7.0);
        icon.paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(18.0, 18.0)), if r.hovered() { p.text } else { p.muted });
        r.widget_info(|| WidgetInfo::labeled(Role::Button, on, name));
        r.on_hover_text(name)
    })
    .inner
}

/// A picture over a word, for the row that adds steps.
pub fn tile(ui: &mut Ui, icon: Icon, word: &str, w: f32) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    ui.painter().rect_filled(rect, 8.0, if r.hovered() { p.hover } else { p.field });
    focus_ring(ui, &r, 8.0);
    icon.paint(ui.painter(), Rect::from_center_size(rect.center_top() + vec2(0.0, 16.0), vec2(18.0, 18.0)), p.accent);
    ui.painter().text(rect.center_bottom() - vec2(0.0, 11.0), Align2::CENTER_CENTER, word, FontId::proportional(12.0), p.text);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), word));
    r
}

/// A setting and what it is now. Clicking opens its controls.
pub fn chip(ui: &mut Ui, caption: &str, value: &str, set: bool, w: f32) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    ui.painter().rect_filled(rect, 8.0, if r.hovered() || open { p.hover } else { p.field });
    focus_ring(ui, &r, 8.0);
    line(ui.painter(), rect.min + vec2(11.0, 6.0), w - 30.0, caption, FontId::proportional(12.0), p.muted);
    line(ui.painter(), rect.min + vec2(11.0, 22.0), w - 20.0, value, semibold(13.5), if set { p.accent } else { p.text });
    Icon::Chevron.paint(ui.painter(), Rect::from_center_size(rect.right_top() + vec2(-15.0, 14.0), vec2(12.0, 12.0)), p.muted);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{caption}: {value}")));
    r
}

/// A large button that also shows its shortcut, drawn as a key.
pub fn big_button(ui: &mut Ui, size: egui::Vec2, word: &str, key: &str, fill: Color32, ink: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let fill = if r.is_pointer_button_down_on() { fill.gamma_multiply(0.8) } else if r.hovered() { fill.gamma_multiply(0.9) } else { fill };
    ui.painter().rect_filled(rect, 9.0, fill);
    focus_ring(ui, &r, 9.0);
    let w = ui.painter().layout_no_wrap(word.into(), semibold(16.0), ink);
    let k = ui.painter().layout_no_wrap(key.into(), semibold(12.0), ink);
    let cap = vec2(k.size().x + 12.0, 21.0);
    let left = rect.center().x - (w.size().x + 10.0 + cap.x) / 2.0;
    let (wide, tall) = (w.size().x, w.size().y);
    ui.painter().galley(pos2(left, rect.center().y - tall / 2.0), w, ink);
    let cap = Rect::from_min_size(pos2(left + wide + 10.0, rect.center().y - cap.y / 2.0), cap);
    ui.painter().rect_stroke(cap, 5.0, Stroke::new(1.0, ink.gamma_multiply(0.5)), StrokeKind::Inside);
    ui.painter().galley(cap.center() - k.size() / 2.0, k, ink);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), word));
    r
}

fn focus_ring(ui: &Ui, r: &Response, radius: f32) {
    if r.has_focus() {
        ui.painter().rect_stroke(r.rect, radius, Stroke::new(1.5, palette(ui).accent), StrokeKind::Outside);
    }
}

/// A drawing of a mouse. Click one of its buttons to choose it.
/// Returns the name of the one under the pointer, or else the chosen one.
pub fn mouse(ui: &mut Ui, chosen: &mut Button, size: egui::Vec2) -> &'static str {
    let p = palette(ui);
    let (body, r) = ui.allocate_exact_size(size, Sense::hover());
    let split = body.top() + size.y * 0.46;
    let wheel = Rect::from_center_size(pos2(body.center().x, body.top() + size.y * 0.25), vec2(12.0, 26.0));
    // Every part is the same rounded body, seen through its own window.
    let part = |area: Rect, fill: Color32| {
        ui.painter().with_clip_rect(area.intersect(ui.clip_rect())).rect_filled(body, size.x / 2.0, fill);
    };
    part(Rect::from_min_max(pos2(body.left(), split + 1.5), body.max), p.field);
    let sides = [
        (Button::Left, "Left button", Rect::from_min_max(body.min, pos2(body.center().x - 1.5, split - 1.5))),
        (Button::Right, "Right button", Rect::from_min_max(pos2(body.center().x + 1.5, body.top()), pos2(body.right(), split - 1.5))),
        // The wheel is small, so it can be clicked a little way around it too.
        (Button::Middle, "Middle button", wheel.expand(6.0)),
    ];
    let (mut under, mut label) = (None, "");
    for (b, name, area) in sides {
        let hit = ui.interact(area, r.id.with(name), Sense::click());
        if hit.hovered() {
            under = Some(name);
        }
        if hit.clicked() {
            *chosen = b;
        }
        let on = *chosen == b;
        if on {
            label = name;
        }
        let pick = |plain: Color32, hover: Color32| if on { p.accent } else if hit.hovered() { hover } else { plain };
        if b == Button::Middle {
            ui.painter().rect_filled(wheel.expand(4.0), 10.0, p.bg);
            ui.painter().rect_filled(wheel, 6.0, pick(p.muted.gamma_multiply(0.55), p.muted));
        } else {
            part(area, pick(p.field, p.hover));
        }
        focus_ring(ui, &hit, 6.0);
        hit.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, name));
    }
    under.unwrap_or(label)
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
    let inside = rect.shrink(10.0);
    let k = (inside.width() / (r - l).max(1) as f32).min(inside.height() / (b - t).max(1) as f32);
    let size = vec2((r - l) as f32 * k, (b - t) as f32 * k);
    let o = egui::Rect::from_center_size(rect.center(), size).min;
    let place = |q: Point| pos2(o.x + (q.x - l) as f32 * k, o.y + (q.y - t) as f32 * k);
    let paint = ui.painter_at(rect.expand(2.0));
    paint.rect_filled(rect, 10.0, p.surface);
    for s in screens {
        let a = place(Point { x: s.x, y: s.y });
        let area = egui::Rect::from_min_size(a, vec2(s.w as f32 * k, s.h as f32 * k)).shrink(1.0);
        paint.rect_filled(area, 5.0, p.field);
    }
    let shown: Vec<&Pin> = pins.iter().filter(|p| p.on).collect();
    for w in shown.windows(2) {
        let a = place(w[0].to.unwrap_or(w[0].at));
        paint.line_segment([a, place(w[1].at)], Stroke::new(1.0, p.muted.gamma_multiply(0.6)));
    }
    let mut hit = None;
    // The lit one goes last, on top of any it overlaps.
    let is_lit = |pin: &Pin| live.map_or(selected == Some(pin.step), |l| l == pin.step);
    for pin in shown.iter().filter(|p| !is_lit(p)).chain(shown.iter().filter(|p| is_lit(p))) {
        let c = place(pin.at);
        let lit = is_lit(pin);
        let (fill, ink) = if lit { (p.accent, p.on_accent) } else { (p.pill, p.text) };
        if let Some(to) = pin.to {
            let (end, line) = (place(to), Stroke::new(2.0, if lit { p.accent } else { p.muted }));
            let back = (c - end).normalized() * 8.0;
            paint.line_segment([c, end], line);
            for turn in [0.5, -0.5] {
                paint.line_segment([end, end + egui::emath::Rot2::from_angle(turn) * back], line);
            }
        }
        paint.circle(c, 9.0, fill, Stroke::new(1.5, p.field));
        paint.text(c, Align2::CENTER_CENTER, pin.step + 1, semibold(11.0), ink);
        if resp.interact_pointer_pos().is_some_and(|m| m.distance(c) < 12.0) {
            hit = Some(pin.step);
        }
    }
    if shown.is_empty() {
        paint.text(rect.center(), Align2::CENTER_CENTER, "Positions show up here", FontId::proportional(13.0), p.muted);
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
