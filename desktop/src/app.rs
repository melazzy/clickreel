//! The window.

use crate::hub::{Hub, Msg};
use crate::keys::Key;
use crate::model::*;
use crate::platform::{self, Screen};
use crate::store::{self, Library, Look, Settings};
use crate::theme::{self, palette, semibold};
use crate::widgets::*;
use eframe::egui::{self, Align, Button as Btn, ComboBox, Frame, Layout, Panel, RichText, ScrollArea, Ui, ViewportCommand, vec2};
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// Which position is waiting to be pointed at.
#[derive(Clone, Copy, PartialEq)]
enum Picking {
    Quick,
    Step(usize),
    DragEnd(usize),
}

/// Which key is waiting to be pressed.
#[derive(Clone, Copy, PartialEq)]
enum Asking {
    Run,
    Record,
    Spot,
    Step(usize),
}

pub struct App {
    lib: Library,
    saved: Library,
    changed_at: Option<Instant>,
    hub: Arc<Hub>,
    news: Receiver<Msg>,
    screens: Vec<Screen>,
    selected: usize,
    picking: Option<Picking>,
    asking: Option<Asking>,
    settings_open: bool,
    renaming: bool,
    /// The message in the bottom bar, and whether it is a problem.
    note: Option<(String, bool)>,
    /// The last profile removed, for Undo.
    removed: Option<(usize, Profile)>,
    trusted: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext) -> App {
        theme::install(&cc.egui_ctx);
        let (lib, problem) = store::load();
        theme::apply(&cc.egui_ctx, lib.settings.look);
        let (hub, news) =
            Hub::start(cc.egui_ctx.clone(), lib.profiles[lib.current].clone(), lib.settings.clone());
        App {
            saved: lib.clone(),
            lib,
            changed_at: None,
            hub,
            news,
            screens: platform::screens(),
            selected: 0,
            picking: None,
            asking: None,
            settings_open: false,
            renaming: false,
            note: problem.map(|p| (p, true)),
            removed: None,
            trusted: platform::allowed(),
        }
    }

    fn p(&mut self) -> &mut Profile {
        &mut self.lib.profiles[self.lib.current]
    }
    fn say(&mut self, m: impl Into<String>) {
        self.note = Some((m.into(), false));
    }
    fn open(&mut self, i: usize) {
        self.lib.current = i.min(self.lib.profiles.len() - 1);
        self.selected = 0;
        self.picking = None;
        self.renaming = false;
    }
    fn add_profile(&mut self, mut p: Profile) {
        let base = p.name.clone();
        let mut n = 2;
        while self.lib.profiles.iter().any(|o| o.name == p.name) {
            p.name = format!("{base} {n}");
            n += 1;
        }
        self.lib.profiles.push(p);
        self.open(self.lib.profiles.len() - 1);
    }
    fn add_step(&mut self, s: Step) {
        let at = if self.p().steps.is_empty() { 0 } else { self.selected + 1 };
        let at = at.min(self.p().steps.len());
        self.p().steps.insert(at, s);
        self.selected = at;
        self.picking = None;
    }

    fn read_news(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.news.try_recv() {
            match m {
                Msg::Problem(t) => self.note = Some((t, true)),
                Msg::Started => {
                    self.note = None;
                    self.picking = None;
                }
                Msg::Finished => {}
                Msg::Escape => {
                    self.picking = None;
                }
                Msg::Spot(at) => {
                    self.screens = platform::screens();
                    self.spot(at);
                }
                Msg::KeyChosen(k) => self.key_chosen(k),
                Msg::Recorded(steps) => {
                    if steps.is_empty() {
                        self.say("Nothing was recorded.");
                        continue;
                    }
                    self.screens = platform::screens();
                    let n = steps.len();
                    let p = self.p();
                    p.mode = Mode::Sequence;
                    p.steps.extend(steps);
                    self.selected = self.p().steps.len() - n;
                    self.say(format!("Recorded {n} {}.", if n == 1 { "step" } else { "steps" }));
                }
            }
            ctx.request_repaint();
        }
    }

    /// The position key was pressed. If nothing was waiting for it, it means
    /// "here too": the next step of a sequence, or the quick click's place.
    fn spot(&mut self, at: Point) {
        match self.picking.take() {
            Some(Picking::Quick) => self.p().quick.at = Some(at),
            Some(Picking::Step(i)) => {
                if let Some(s) = self.p().steps.get_mut(i) {
                    match &mut s.action {
                        Action::Click { at: a, .. } | Action::Scroll { at: a, .. } => *a = Some(at),
                        Action::Drag { from, .. } => *from = at,
                        _ => {}
                    }
                }
            }
            Some(Picking::DragEnd(i)) => {
                if let Some(Step { action: Action::Drag { to, .. }, .. }) = self.p().steps.get_mut(i) {
                    *to = at;
                }
            }
            None if self.p().mode == Mode::Quick => self.p().quick.at = Some(at),
            None => {
                self.add_step(Step::click(Some(at)));
                self.say(format!("Added step {}: click at {}, {}.", self.selected + 1, at.x, at.y));
            }
        }
    }

    fn key_chosen(&mut self, k: Key) {
        let Some(what) = self.asking.take() else { return };
        let s = &self.lib.settings;
        let others: Vec<Key> = match what {
            Asking::Run => vec![s.record_key, s.spot_key],
            Asking::Record => vec![s.run_key, s.spot_key],
            Asking::Spot => vec![s.run_key, s.record_key],
            Asking::Step(_) => s.reserved().to_vec(),
        };
        if others.contains(&k) {
            self.note = Some((format!("{} is already a Clickreel shortcut. Choose another key.", k.label()), true));
            return;
        }
        match what {
            Asking::Run => self.lib.settings.run_key = k,
            Asking::Record => self.lib.settings.record_key = k,
            Asking::Spot => self.lib.settings.spot_key = k,
            Asking::Step(i) => {
                if let Some(Step { action: Action::Key { key, .. }, .. }) = self.p().steps.get_mut(i) {
                    *key = k;
                }
            }
        }
    }

    /// A button showing a key; click it and press another to change it.
    fn key_button(&mut self, ui: &mut Ui, what: Asking, k: Key) {
        let waiting = self.asking == Some(what);
        let text = if waiting { "Press a key…" } else { k.label() };
        if ui.add(Btn::new(text).selected(waiting).min_size(vec2(110.0, 28.0))).clicked() {
            self.asking = (!waiting).then_some(what);
            self.hub.choosing_key.store(!waiting, SeqCst);
        }
    }

    /// "Anywhere the pointer is" or a fixed spot, with a way to point at it.
    fn place(&mut self, ui: &mut Ui, what: Picking, at: Option<Point>, optional: bool) -> Option<Point> {
        let mut at = at;
        ui.horizontal(|ui| {
            if optional {
                let mut fixed = at.is_some();
                let before = fixed;
                choice(ui, &mut fixed, &[(false, "At the pointer"), (true, "Fixed spot")]);
                if fixed != before {
                    at = fixed.then(|| self.screens.first().map_or(Point { x: 200, y: 200 }, |s| Point { x: s.x + s.w / 2, y: s.y + s.h / 2 }));
                    self.picking = fixed.then_some(what);
                }
            }
            if let Some(p) = &mut at {
                ui.add(egui::DragValue::new(&mut p.x).prefix("x ")).on_hover_text("Pixels from the left");
                ui.add(egui::DragValue::new(&mut p.y).prefix("y ")).on_hover_text("Pixels from the top");
                let waiting = self.picking == Some(what);
                if ui.add(Btn::new("Pick").selected(waiting)).clicked() {
                    self.picking = (!waiting).then_some(what);
                }
            }
        });
        if self.picking == Some(what) {
            let pal = palette(ui);
            let key = self.lib.settings.spot_key.label();
            Frame::new().fill(pal.tint).corner_radius(6).inner_margin(10).show(ui, |ui| {
                ui.label(format!("Put the pointer on the spot and press {key}. Esc cancels."));
            });
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        }
        at
    }

    // ---- top bar -------------------------------------------------------

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            if self.renaming {
                let r = ui.add(egui::TextEdit::singleline(&mut self.p().name).desired_width(200.0));
                r.request_focus();
                if r.lost_focus() || ui.button("Done").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.renaming = false;
                    self.p().tidy();
                }
            } else {
                let names: Vec<String> = self.lib.profiles.iter().map(|p| p.name.clone()).collect();
                let mut pick = self.lib.current;
                ComboBox::from_id_salt("profiles")
                    .width(210.0)
                    .selected_text(RichText::new(&names[pick]).font(semibold(15.0)))
                    .show_ui(ui, |ui| {
                        for (i, n) in names.iter().enumerate() {
                            ui.selectable_value(&mut pick, i, n);
                        }
                    });
                if pick != self.lib.current {
                    self.open(pick);
                }
            }
            if ui.button("New").on_hover_text("Start a new profile").clicked() {
                self.add_profile(Profile::default());
                self.renaming = true;
            }
            ui.menu_button("Profile", |ui| {
                ui.set_min_width(150.0);
                if ui.button("Rename").clicked() {
                    self.renaming = true;
                    ui.close();
                }
                if ui.button("Duplicate").clicked() {
                    let p = self.p().clone();
                    self.add_profile(p);
                    ui.close();
                }
                if ui.button("Import…").clicked() {
                    ui.close();
                    self.import();
                }
                if ui.button("Export…").clicked() {
                    ui.close();
                    self.export();
                }
                ui.separator();
                if ui.button(RichText::new("Delete").color(palette(ui).danger)).clicked() {
                    let i = self.lib.current;
                    let gone = self.lib.profiles.remove(i);
                    if self.lib.profiles.is_empty() {
                        self.lib.profiles.push(Profile::default());
                    }
                    self.say(format!("Deleted {}.", gone.name));
                    self.removed = Some((i, gone));
                    self.open(i);
                    ui.close();
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Settings").clicked() {
                    self.settings_open = true;
                }
            });
        });
    }

    fn import(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Clickreel profile", &["json"]).pick_file() else { return };
        match std::fs::read_to_string(path).map_err(|e| format!("Couldn't open the file: {e}.")).and_then(|t| Profile::from_json(&t)) {
            Ok(p) => {
                let moved = p.made_on != std::env::consts::OS;
                let from = match p.made_on.as_str() {
                    "android" => "Android",
                    "macos" => "a Mac",
                    "windows" => "Windows",
                    _ => "another system",
                };
                self.add_profile(p);
                self.p().made_on = std::env::consts::OS.into();
                if moved {
                    self.say(format!("Imported. It was made on {from}, so check the positions."));
                } else {
                    self.say("Imported.");
                }
            }
            Err(e) => self.note = Some((e, true)),
        }
    }

    fn export(&mut self) {
        let p = self.p().clone();
        let safe: String = p.name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Clickreel profile", &["json"])
            .set_file_name(format!("{safe}.json"))
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, p.to_json()) {
            Ok(()) => self.say(format!("Exported to {}.", path.display())),
            Err(e) => self.note = Some((format!("Couldn't export: {e}."), true)),
        }
    }

    // ---- side: when to start, when to stop, how much to vary -----------

    fn side(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 6.0;
        let sequence = self.p().mode == Mode::Sequence;
        let p = self.p();
        heading(ui, "Start");
        let mut delay = (p.start.delay_ms > 0).then_some(p.start.delay_ms);
        limit(ui, "After a wait", &mut delay, 3000, |ui, v| {
            time(ui, v, 1);
        });
        p.start.delay_ms = delay.unwrap_or(0);
        ui.horizontal(|ui| {
            let mut on = p.start.at_time.is_some();
            if check(ui, &mut on, "At a time").changed() {
                let t = chrono::Local::now() + chrono::Duration::minutes(5);
                p.start.at_time = on.then(|| t.format("%H:%M:00").to_string());
            }
            if let Some(t) = &mut p.start.at_time {
                let bad = parse_time(t).is_none();
                let mut e = egui::TextEdit::singleline(t).desired_width(76.0);
                if bad {
                    e = e.text_color(palette(ui).danger);
                }
                ui.add(e).on_hover_text("24-hour time, such as 18:30:00");
            }
        });
        ui.add_space(14.0);

        heading(ui, "Stop");
        limit(ui, "After clicks", &mut p.stop.clicks, 100, |ui, v| {
            count(ui, v, 1..=1_000_000_000, "");
        });
        if sequence {
            limit(ui, "After loops", &mut p.stop.loops, 10, |ui, v| {
                count(ui, v, 1..=1_000_000_000, "");
            });
        }
        limit(ui, "After time", &mut p.stop.after_ms, 60_000, |ui, v| {
            time(ui, v, 1);
        });
        if p.stop.clicks.is_none() && p.stop.after_ms.is_none() && (p.stop.loops.is_none() || !sequence) {
            hint(ui, "Runs until you stop it.");
        }
        ui.add_space(14.0);

        heading(ui, "Random variation");
        let side_row = |ui: &mut Ui, label: &str, add: &mut dyn FnMut(&mut Ui)| {
            ui.horizontal(|ui| {
                ui.label(label);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| add(ui));
            });
        };
        let v = &mut p.vary;
        side_row(ui, "Timing", &mut |ui| {
            count(ui, &mut v.timing_pct, 0..=90, " %").on_hover_text("Each wait is up to this much shorter or longer");
        });
        side_row(ui, "Hold time", &mut |ui| {
            count(ui, &mut v.hold_pct, 0..=90, " %").on_hover_text("Each hold is up to this much shorter or longer");
        });
        side_row(ui, "Position", &mut |ui| {
            count(ui, &mut v.position_px, 0..=500, " px").on_hover_text("Fixed spots land up to this far away");
        });
    }

    // ---- quick click ---------------------------------------------------

    fn quick(&mut self, ui: &mut Ui) {
        let at = self.p().quick.at;
        let q = &mut self.p().quick;
        ui.add_space(6.0);
        row(ui, "Button", |ui| choice(ui, &mut q.button, BUTTONS));
        row(ui, "Do", |ui| {
            choice(
                ui,
                &mut q.kind,
                &[(QuickKind::Single, "Click"), (QuickKind::Double, "Double click"), (QuickKind::Hold, "Click and hold")],
            )
        });
        if q.kind == QuickKind::Hold {
            row(ui, "Hold", |ui| {
                choice(ui, &mut q.hold_forever, &[(false, "For a time"), (true, "Until stopped")]);
                if !q.hold_forever {
                    time(ui, &mut q.hold_ms, 1);
                }
            });
            if !q.hold_forever {
                row(ui, "Then let go for", |ui| time(ui, &mut q.hold_gap_ms, 0));
            }
        } else {
            row(ui, "Every", |ui| {
                time(ui, &mut q.interval_ms, 1);
                let rate = 1000.0 / q.interval_ms.max(1) as f64;
                let what = if q.kind == QuickKind::Double { "double clicks" } else { "clicks" };
                let t = if rate >= 1.0 {
                    let n = format!("{rate:.1}");
                    format!("{} {what} a second", n.trim_end_matches(".0"))
                } else {
                    format!("{:.1} {what} a minute", rate * 60.0)
                };
                ui.label(RichText::new(t).color(palette(ui).muted));
            });
        }
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(vec2(112.0, 28.0), Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_width(112.0);
                ui.label(RichText::new("Where").color(palette(ui).muted));
            });
            ui.vertical(|ui| {
                let new = self.place(ui, Picking::Quick, at, true);
                self.p().quick.at = new;
            });
        });
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button("Turn into a sequence").on_hover_text("Copy this click into the step list and carry on from there").clicked() {
                let q = self.p().quick.clone();
                let hold = q.kind == QuickKind::Hold;
                let mut s = Step::click(q.at);
                if let Action::Click { button, hold_ms, .. } = &mut s.action {
                    *button = q.button;
                    if hold {
                        *hold_ms = q.hold_ms;
                    }
                }
                s.delay_ms = if hold { q.hold_gap_ms } else { q.interval_ms.saturating_sub(30) };
                if q.kind == QuickKind::Double {
                    s.repeat = 2;
                    s.gap_ms = 50;
                }
                self.selected = self.p().steps.len().saturating_sub(1);
                self.add_step(s);
                self.p().mode = Mode::Sequence;
            }
        });
    }

    // ---- sequence ------------------------------------------------------

    fn sequence(&mut self, ui: &mut Ui, live: Option<usize>) {
        let spot_key = self.lib.settings.spot_key.label();
        let n = self.p().steps.len();
        self.selected = self.selected.min(n.saturating_sub(1));

        Panel::left("steps").resizable(false).exact_size(300.0).frame(Frame::new().inner_margin(egui::Margin { right: 16, ..Default::default() })).show_separator_line(false).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.menu_button("Add step", |ui| {
                    ui.set_min_width(140.0);
                    let c = self.screens.first().map_or(Point { x: 200, y: 200 }, |s| Point { x: s.x + s.w / 2, y: s.y + s.h / 2 });
                    let kinds = [
                        ("Click or hold", Step::click(Some(c))),
                        ("Drag", Step::drag(c, Point { x: c.x + 200, ..c })),
                        ("Scroll", Step::scroll(None)),
                        ("Key press", Step::key(Key::Space)),
                        ("Wait", Step::wait()),
                    ];
                    for (label, step) in kinds {
                        if ui.button(label).clicked() {
                            let pick = step.point().is_some();
                            self.add_step(step);
                            if pick {
                                self.picking = Some(Picking::Step(self.selected));
                            }
                            ui.close();
                        }
                    }
                });
                if n > 0 {
                    self.step_tools(ui);
                }
            });
            ui.add_space(4.0);
            if n == 0 {
                ui.add_space(10.0);
                ui.label("No steps yet.");
                hint(ui, format!("Quickest way: point at each place in turn and press {spot_key}. You can also record your own clicks, or use Add step."));
                return;
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for i in 0..self.p().steps.len() {
                    self.step_row(ui, i, live);
                }
            });
        });

        egui::CentralPanel::no_frame().show(ui, |ui| {
            let pins: Vec<Pin> = self
                .p()
                .steps
                .iter()
                .enumerate()
                .filter_map(|(i, s)| {
                    let to = if let Action::Drag { to, .. } = s.action { Some(to) } else { None };
                    Some(Pin { step: i, at: s.point()?, to, on: s.enabled })
                })
                .collect();
            if let Some(i) = map(ui, &self.screens, &pins, Some(self.selected), live, 150.0) {
                self.selected = i;
                self.picking = None;
            }
            ui.add_space(8.0);
            if self.selected < self.p().steps.len() {
                ScrollArea::vertical().id_salt("editor").auto_shrink(false).show(ui, |ui| self.editor(ui));
            }
        });
    }

    fn step_tools(&mut self, ui: &mut Ui) {
        let (i, n) = (self.selected, self.p().steps.len());
        ui.spacing_mut().item_spacing.x = 4.0;
        let tool = |ui: &mut Ui, on: bool, t: &str, tip: &str| {
            ui.add_enabled(on, Btn::new(t).min_size(vec2(28.0, 28.0))).on_hover_text(tip).clicked()
        };
        if tool(ui, i > 0, "↑", "Move earlier") {
            self.p().steps.swap(i, i - 1);
            self.selected -= 1;
        }
        if tool(ui, i + 1 < n, "↓", "Move later") {
            self.p().steps.swap(i, i + 1);
            self.selected += 1;
        }
        if tool(ui, true, "Copy", "Make a copy below") {
            let s = self.p().steps[i].clone();
            self.add_step(s);
        }
        if tool(ui, true, "Delete", "Remove this step") {
            self.p().steps.remove(i);
            self.picking = None;
        }
    }

    fn step_row(&mut self, ui: &mut Ui, i: usize, live: Option<usize>) {
        let pal = palette(ui);
        let on = self.selected == i;
        let s = self.p().steps[i].clone();
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 46.0), egui::Sense::click());
        if ui.is_rect_visible(rect) {
            let fill = if on { pal.tint } else if resp.hovered() { pal.panel } else { egui::Color32::TRANSPARENT };
            let paint = ui.painter_at(rect);
            paint.rect_filled(rect, 6.0, fill);
            let ink = if s.enabled { pal.text } else { pal.muted.gamma_multiply(0.7) };
            let c = rect.left_center() + vec2(20.0, 0.0);
            let lit = live == Some(i);
            paint.circle_filled(c, 11.0, if lit { pal.accent } else { pal.field });
            paint.text(c, egui::Align2::CENTER_CENTER, i + 1, semibold(12.0), if lit { pal.on_accent } else { ink });
            let (title, detail) = describe(&s);
            let x = rect.left() + 42.0;
            let room = rect.width() - 50.0;
            let line = |t: String, font: egui::FontId, color, y: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(t, font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                let g = paint.layout_job(job);
                paint.galley(egui::pos2(x, y), g, color);
            };
            line(title, semibold(14.0), ink, rect.top() + 5.0);
            line(detail, egui::FontId::proportional(12.5), pal.muted, rect.top() + 24.0);
        }
        if resp.clicked() {
            self.selected = i;
            self.picking = None;
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        let i = self.selected;
        let mut s = self.p().steps[i].clone();
        ui.horizontal(|ui| {
            heading(ui, &format!("Step {}", i + 1));
            check(ui, &mut s.enabled, "On");
        });
        let presses = &[(Press::Tap, "Press and let go"), (Press::Down, "Keep down"), (Press::Up, "Let go")];
        match &mut s.action {
            Action::Click { at, button, press, hold_ms } => {
                row(ui, "Where", |ui| ui.vertical(|ui| *at = self.place(ui, Picking::Step(i), *at, true)));
                row(ui, "Button", |ui| choice(ui, button, BUTTONS));
                row(ui, "Do", |ui| choice(ui, press, presses));
                match press {
                    Press::Tap => {
                        row(ui, "Hold for", |ui| time(ui, hold_ms, 1));
                    }
                    Press::Down => hint(ui, "Stays down through the next steps, until a “Let go” step or the end of the loop."),
                    Press::Up => hint(ui, "Lets go of a button an earlier step kept down."),
                }
            }
            Action::Drag { from, to, button, duration_ms } => {
                row(ui, "From", |ui| ui.vertical(|ui| *from = self.place(ui, Picking::Step(i), Some(*from), false).unwrap_or(*from)));
                row(ui, "To", |ui| ui.vertical(|ui| *to = self.place(ui, Picking::DragEnd(i), Some(*to), false).unwrap_or(*to)));
                row(ui, "Button", |ui| choice(ui, button, BUTTONS));
                row(ui, "Take", |ui| time(ui, duration_ms, 10));
            }
            Action::Scroll { at, amount, duration_ms } => {
                row(ui, "Where", |ui| ui.vertical(|ui| *at = self.place(ui, Picking::Step(i), *at, true)));
                let (mut down, mut n) = (*amount >= 0, amount.unsigned_abs());
                row(ui, "Scroll", |ui| {
                    choice(ui, &mut down, &[(false, "Up"), (true, "Down")]);
                    let unit = if n == 1 { " notch" } else { " notches" };
                    count(ui, &mut n, 1..=1000, unit);
                });
                *amount = if down { n as i32 } else { -(n as i32) };
                row(ui, "Take", |ui| time(ui, duration_ms, 0));
            }
            Action::Key { key, press, hold_ms } => {
                row(ui, "Key", |ui| self.key_button(ui, Asking::Step(i), *key));
                row(ui, "Do", |ui| choice(ui, press, presses));
                match press {
                    Press::Tap => {
                        row(ui, "Hold for", |ui| time(ui, hold_ms, 1));
                    }
                    Press::Down => hint(ui, "Stays down through the next steps, until a “Let go” step or the end of the loop."),
                    Press::Up => hint(ui, "Lets go of a key an earlier step kept down."),
                }
            }
            Action::Wait => {}
        }
        if s.action != Action::Wait {
            row(ui, "Repeat", |ui| {
                let unit = if s.repeat == 1 { " time" } else { " times" };
                count(ui, &mut s.repeat, 1..=1_000_000, unit);
                if s.repeat > 1 {
                    ui.label("every");
                    time(ui, &mut s.gap_ms, 0).on_hover_text("Pause between repeats");
                }
            });
        }
        row(ui, if s.action == Action::Wait { "Wait" } else { "Then wait" }, |ui| time(ui, &mut s.delay_ms, 0));
        row(ui, "Name", |ui| ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("Optional").desired_width(180.0)));
        // `place` may have been answered this frame; the list is still the same.
        if let Some(slot) = self.p().steps.get_mut(i) {
            *slot = s;
        }
    }

    // ---- bottom bar ----------------------------------------------------

    fn bottom(&mut self, ui: &mut Ui) {
        let pal = palette(ui);
        let run = self.hub.running();
        let recording = self.hub.is_recording();
        ui.horizontal_centered(|ui| {
            let key = self.lib.settings.run_key.label();
            let big = |t: String, fill, ink| {
                Btn::new(RichText::new(t).font(semibold(16.0)).color(ink)).fill(fill).min_size(vec2(170.0, 42.0)).corner_radius(8)
            };
            if run.is_some() {
                if ui.add(big(format!("Stop   {key}"), pal.danger, pal.on_danger)).clicked() {
                    self.hub.stop();
                }
            } else if ui.add_enabled(!recording, big(format!("Start   {key}"), pal.accent, pal.on_accent)).clicked() {
                self.hub.run(true);
            }
            let rkey = self.lib.settings.record_key.label();
            if recording {
                if ui.add(big(format!("Finish   {rkey}"), pal.danger, pal.on_danger).min_size(vec2(130.0, 42.0))).clicked() {
                    self.hub.record_stop(true);
                }
            } else if ui
                .add_enabled(run.is_none(), Btn::new(format!("Record   {rkey}")).min_size(vec2(120.0, 42.0)).corner_radius(8))
                .on_hover_text("Watch what you do and turn it into steps")
                .clicked()
            {
                self.note = None;
                self.hub.record_start();
            }
            ui.add_space(8.0);
            if let Some(c) = &run {
                let begins = c.begins.lock().unwrap().unwrap_or_else(Instant::now);
                let now = Instant::now();
                let t = if now < begins {
                    let left = begins - now;
                    let secs = left.as_secs() + 1;
                    if secs >= 3600 {
                        format!("Starts in {} h {} min", secs / 3600, secs % 3600 / 60)
                    } else if secs >= 60 {
                        format!("Starts in {} min {} s", secs / 60, secs % 60)
                    } else {
                        format!("Starts in {secs}. Put the pointer where you want it.")
                    }
                } else {
                    let s = (now - begins).as_secs();
                    let clicks = c.clicks.load(SeqCst);
                    let mut t = format!("{clicks} {}   {}:{:02}", if clicks == 1 { "click" } else { "clicks" }, s / 60, s % 60);
                    if self.p().mode == Mode::Sequence {
                        t = format!("Loop {}   {t}", c.loops.load(SeqCst) + 1);
                    }
                    t
                };
                ui.label(RichText::new(t).font(semibold(15.0)));
                ui.ctx().request_repaint_after(Duration::from_millis(60));
            } else if recording {
                let n = self.hub.recorded_so_far();
                ui.label(RichText::new(format!("Recording. {n} {} so far.", if n == 1 { "press" } else { "presses" })).font(semibold(15.0)).color(pal.danger));
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            } else if let Some((text, bad)) = self.note.clone() {
                if self.removed.is_some() && ui.button("Undo").clicked() {
                    let (i, p) = self.removed.take().expect("just checked");
                    self.lib.profiles.insert(i.min(self.lib.profiles.len()), p);
                    self.open(i);
                    self.note = None;
                }
                ui.add(egui::Label::new(RichText::new(text).color(if bad { pal.danger } else { pal.muted })).wrap());
            } else if cfg!(target_os = "macos") {
                hint(ui, "On a MacBook, hold fn to press the F keys.");
            }
        });
    }

    fn settings(&mut self, ctx: &egui::Context) {
        let r = egui::Modal::new(egui::Id::unique("settings")).frame(Frame::popup(&ctx.global_style()).inner_margin(22)).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading("Settings");
            ui.add_space(6.0);
            let s = self.lib.settings.clone();
            heading(ui, "Shortcuts");
            hint(ui, "These work in any app. Click one, then press the new key.");
            row(ui, "Start and stop", |ui| self.key_button(ui, Asking::Run, s.run_key));
            row(ui, "Record", |ui| self.key_button(ui, Asking::Record, s.record_key));
            row(ui, "Mark position", |ui| self.key_button(ui, Asking::Spot, s.spot_key));
            let s = &mut self.lib.settings;
            check(ui, &mut s.hold_to_run, "Only run while the start key is held down");
            ui.add_space(10.0);
            heading(ui, "Window");
            check(ui, &mut s.on_top, "Keep on top of other windows");
            check(ui, &mut s.minimise, "Minimise while running");
            row(ui, "Appearance", |ui| {
                choice(ui, &mut s.look, &[(Look::System, "System"), (Look::Light, "Light"), (Look::Dark, "Dark")])
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Done").clicked() {
                    self.settings_open = false;
                }
                if ui.button("Reset to defaults").clicked() {
                    self.lib.settings = Settings::default();
                }
            });
            // Messages in the bottom bar are behind this window.
            if let Some((t, true)) = &self.note {
                ui.label(RichText::new(t).color(palette(ui).danger));
            }
        });
        if r.should_close() && self.asking.is_none() {
            self.settings_open = false;
        }
        if !self.settings_open && self.asking.take().is_some() {
            self.hub.choosing_key.store(false, SeqCst);
        }
    }

    /// Passes changes to the engine at once and to disk shortly after.
    fn sync(&mut self, ctx: &egui::Context) {
        if self.lib != self.saved {
            if self.lib.settings != self.saved.settings {
                theme::apply(ctx, self.lib.settings.look);
                self.set_level(ctx);
                *self.hub.settings.lock().unwrap() = self.lib.settings.clone();
            }
            *self.hub.profile.lock().unwrap() = self.lib.profiles[self.lib.current].clone();
            self.saved = self.lib.clone();
            self.changed_at = Some(Instant::now());
        }
        if let Some(t) = self.changed_at {
            if t.elapsed() > Duration::from_millis(400) {
                self.save();
            } else {
                ctx.request_repaint_after(Duration::from_millis(420));
            }
        }
    }
    fn save(&mut self) {
        self.changed_at = None;
        if let Err(e) = store::save(&self.lib) {
            self.note = Some((e, true));
        }
    }
    fn set_level(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(ViewportCommand::WindowLevel(if self.lib.settings.on_top {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
    }
}

const BUTTONS: &[(Button, &str)] = &[(Button::Left, "Left"), (Button::Right, "Right"), (Button::Middle, "Middle")];

/// Two lines for the step list: what it does, and its timing.
fn describe(s: &Step) -> (String, String) {
    let place = |p: &Option<Point>| p.map_or("at the pointer".to_string(), |p| format!("at {}, {}", p.x, p.y));
    let b = |b: &Button| match b {
        Button::Left => "",
        Button::Right => "Right ",
        Button::Middle => "Middle ",
    };
    let cap = |t: String| t[..1].to_uppercase() + &t[1..];
    let (title, mut detail) = match &s.action {
        Action::Click { at, button, press: Press::Tap, hold_ms } if *hold_ms >= 300 => {
            (cap(format!("{}click and hold", b(button).to_lowercase())), format!("{}, {}", say_ms(*hold_ms), place(at)))
        }
        Action::Click { at, button, press, .. } => {
            let t = match press {
                Press::Tap => "click",
                Press::Down => "button down",
                Press::Up => "button up",
            };
            (cap(format!("{}{t}", b(button).to_lowercase())), place(at))
        }
        Action::Drag { from, to, .. } => ("Drag".into(), format!("{}, {} to {}, {}", from.x, from.y, to.x, to.y)),
        Action::Scroll { at, amount, .. } => {
            (format!("Scroll {} {}", if *amount < 0 { "up" } else { "down" }, amount.abs()), place(at))
        }
        Action::Key { key, press, hold_ms } => match press {
            Press::Tap if *hold_ms >= 300 => (format!("Hold {}", key.label()), say_ms(*hold_ms)),
            Press::Tap => (format!("Press {}", key.label()), String::new()),
            Press::Down => (format!("{} down", key.label()), String::new()),
            Press::Up => (format!("{} up", key.label()), String::new()),
        },
        Action::Wait => ("Wait".into(), say_ms(s.delay_ms)),
    };
    let mut title = if s.name.trim().is_empty() { title } else { format!("{}: {}", s.name.trim(), title) };
    if s.repeat > 1 {
        title += &format!(" × {}", s.repeat);
    }
    if s.action != Action::Wait && s.delay_ms > 0 {
        detail = if detail.is_empty() { "wait".into() } else { detail + ", then wait" };
        detail += &format!(" {}", say_ms(s.delay_ms));
    }
    let mut c = detail.chars();
    let detail = c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str());
    (title, detail)
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.read_news(ctx);
        self.sync(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let pal = palette(ui);
        let run = self.hub.running();
        let live = run.as_ref().map(|c| c.step.load(SeqCst)).filter(|s| *s != usize::MAX);
        let busy = run.is_some() || self.hub.is_recording();

        if !self.trusted {
            self.trusted = platform::allowed();
            Panel::top("permission").frame(Frame::new().fill(pal.tint).inner_margin(12)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Open settings").clicked() {
                        platform::ask_permission();
                    }
                    ui.label("To click for you, Clickreel needs to be switched on under Privacy & Security > Accessibility.");
                });
            });
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let bar = Frame::new().fill(pal.panel).inner_margin(egui::Margin::symmetric(16, 10));
        Panel::top("top").frame(bar).show(ui, |ui| ui.add_enabled_ui(!busy, |ui| self.top(ui)));
        Panel::bottom("bottom").frame(bar).exact_size(64.0).show(ui, |ui| self.bottom(ui));
        Panel::right("side").resizable(false).exact_size(236.0).frame(Frame::new().fill(pal.bg).inner_margin(16)).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| self.side(ui));
        });
        egui::CentralPanel::default().frame(Frame::new().fill(pal.bg).inner_margin(16)).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| {
                let before = self.p().mode;
                choice(ui, &mut self.p().mode, &[(Mode::Quick, "Quick click"), (Mode::Sequence, "Sequence")]);
                if before != self.p().mode {
                    self.picking = None;
                }
                ui.add_space(8.0);
                match self.p().mode {
                    Mode::Quick => self.quick(ui),
                    Mode::Sequence => self.sequence(ui, live),
                }
            });
        });
        if self.settings_open {
            self.settings(&ctx);
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.hub.shut_down();
        self.save();
    }
}
