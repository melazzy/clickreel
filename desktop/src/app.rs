//! The window.

use crate::hub::{Hub, Msg};
use crate::icons::Icon;
use crate::keys::Key;
use crate::model::*;
use crate::platform::{self, Screen};
use crate::store::{self, Library, Look, Settings};
use crate::theme::{self, palette, semibold};
use crate::widgets::*;
use eframe::egui::{
    self, Align, Button as Btn, Frame, Layout, Margin, Panel, Popup, PopupCloseBehavior, RectAlign, RichText, ScrollArea, Ui, Vec2, ViewportCommand, vec2,
};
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
    /// What the window was last sized for: the mode, and whether the macOS
    /// permission message is showing.
    sized_for: (Mode, bool),
    /// The size each mode was left at, if it was changed by hand.
    sizes: [Option<Vec2>; 2],
    /// The step being dragged to a new place in the list.
    dragging: Option<usize>,
    /// A step to scroll to: one just added, or the one running.
    reveal: Option<usize>,
    shown_live: Option<usize>,
}

/// The window is a small panel for quick clicks and widens for a sequence.
pub fn window_size(mode: Mode, trusted: bool) -> Vec2 {
    let extra = if trusted { 0.0 } else { 76.0 };
    match mode {
        Mode::Quick => vec2(440.0, 418.0 + extra),
        Mode::Sequence => vec2(800.0, 540.0 + extra),
    }
}
pub fn least_size(mode: Mode, trusted: bool) -> Vec2 {
    match mode {
        Mode::Quick => window_size(mode, trusted),
        Mode::Sequence => vec2(800.0, 440.0),
    }
}

impl App {
    pub fn new(cc: &eframe::CreationContext, (lib, problem): (Library, Option<String>)) -> App {
        theme::install(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, lib.settings.look);
        let (hub, news) =
            Hub::start(cc.egui_ctx.clone(), lib.profiles[lib.current].clone(), lib.settings.clone());
        let trusted = platform::allowed();
        App {
            sized_for: (lib.profiles[lib.current].mode, trusted),
            sizes: [None; 2],
            dragging: None,
            reveal: None,
            shown_live: None,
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
            trusted,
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
        self.reveal = Some(at);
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
                    self.reveal = Some(self.selected);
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
        if ui.add(Btn::new(text).selected(waiting).min_size(vec2(112.0, H))).clicked() {
            self.asking = (!waiting).then_some(what);
            self.hub.choosing_key.store(!waiting, SeqCst);
        }
    }

    /// The middle of the main screen.
    fn middle(&self) -> Point {
        self.screens.first().map_or(Point { x: 200, y: 200 }, |s| Point { x: s.x + s.w / 2, y: s.y + s.h / 2 })
    }

    /// "Anywhere the pointer is" or a fixed spot, with a way to point at it.
    fn place(&mut self, ui: &mut Ui, what: Picking, at: Option<Point>, optional: bool) -> Option<Point> {
        let mut at = at;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if optional {
                let mut fixed = at.is_some();
                let before = fixed;
                choice(ui, &mut fixed, &[(false, "At the pointer"), (true, "Fixed spot")], 0.0);
                if fixed != before {
                    at = fixed.then(|| self.middle());
                    self.picking = fixed.then_some(what);
                }
            }
            if let Some(p) = &mut at {
                ui.add_sized(vec2(62.0, H), egui::DragValue::new(&mut p.x).prefix("x ")).on_hover_text("Pixels from the left");
                ui.add_sized(vec2(62.0, H), egui::DragValue::new(&mut p.y).prefix("y ")).on_hover_text("Pixels from the top");
                let waiting = self.picking == Some(what);
                if ui.add(Btn::new("Pick").selected(waiting).min_size(vec2(50.0, H))).on_hover_text("Point at the spot").clicked() {
                    self.picking = (!waiting).then_some(what);
                }
            }
        });
        at
    }

    // ---- top bar -------------------------------------------------------

    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            // The right-hand side first, so that the name gets what is left.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if icon_button(ui, true, Icon::Settings, "Settings").clicked() {
                    self.settings_open = true;
                }
                let before = self.p().mode;
                choice(ui, &mut self.p().mode, &[(Mode::Quick, "Quick"), (Mode::Sequence, "Sequence")], 0.0);
                if before != self.p().mode {
                    self.picking = None;
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| self.profiles(ui));
            });
        });
    }

    /// The profile's name; clicking it lists the others and what can be done.
    fn profiles(&mut self, ui: &mut Ui) {
        if self.renaming {
            let w = (ui.available_width() - 66.0).min(220.0);
            let r = ui.add(egui::TextEdit::singleline(&mut self.p().name).desired_width(w).margin(Margin::symmetric(8, 6)));
            r.request_focus();
            if r.lost_focus() || ui.button("Done").clicked() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.renaming = false;
                self.p().tidy();
            }
            return;
        }
        let name = self.p().name.clone();
        let pal = palette(ui);
        let text = ui.painter().layout_no_wrap(name.clone(), semibold(16.0), pal.text);
        let w = (text.size().x + 34.0).min(ui.available_width());
        let (rect, r) = ui.allocate_exact_size(vec2(w, H), egui::Sense::click());
        if r.hovered() || Popup::is_id_open(ui.ctx(), Popup::default_response_id(&r)) {
            ui.painter().rect_filled(rect.expand2(vec2(6.0, 0.0)), 7.0, pal.hover);
        }
        line(ui.painter(), rect.left_center() - vec2(0.0, text.size().y / 2.0), w - 22.0, &name, semibold(16.0), pal.text);
        Icon::Chevron.paint(ui.painter(), egui::Rect::from_center_size(rect.right_center() - vec2(10.0, 0.0), vec2(13.0, 13.0)), pal.muted);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, ui.is_enabled(), format!("Profile: {name}")));

        Popup::menu(&r).width(212.0).gap(6.0).show(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
            let names: Vec<String> = self.lib.profiles.iter().map(|p| p.name.clone()).collect();
            ScrollArea::vertical().max_height(150.0).show(ui, |ui| {
                ui.with_layout(Layout::top_down_justified(Align::Min), |ui| {
                    for (i, n) in names.iter().enumerate() {
                        let on = i == self.lib.current;
                        let text = RichText::new(n).color(if on { pal.accent } else { pal.text });
                        if ui.add(Btn::new(text).fill(if on { pal.tint } else { egui::Color32::TRANSPARENT }).truncate()).clicked() {
                            self.open(i);
                        }
                    }
                });
            });
            ui.add_space(2.0);
            ui.separator();
            ui.add_space(2.0);
            let pair = vec2(103.0, H);
            ui.horizontal(|ui| {
                if ui.add_sized(pair, Btn::new("New")).clicked() {
                    self.add_profile(Profile::default());
                    self.renaming = true;
                }
                if ui.add_sized(pair, Btn::new("Duplicate")).clicked() {
                    let p = self.p().clone();
                    self.add_profile(p);
                }
            });
            ui.horizontal(|ui| {
                if ui.add_sized(pair, Btn::new("Rename")).clicked() {
                    self.renaming = true;
                }
                if ui.add_sized(pair, Btn::new(RichText::new("Delete").color(pal.danger))).clicked() {
                    self.delete();
                }
            });
            ui.horizontal(|ui| {
                if ui.add_sized(pair, Btn::new("Import…")).clicked() {
                    self.import();
                }
                if ui.add_sized(pair, Btn::new("Export…")).clicked() {
                    self.export();
                }
            });
        });
    }

    fn delete(&mut self) {
        let i = self.lib.current;
        let gone = self.lib.profiles.remove(i);
        if self.lib.profiles.is_empty() {
            self.lib.profiles.push(Profile::default());
        }
        self.say(format!("Deleted {}.", gone.name));
        self.removed = Some((i, gone));
        self.open(i);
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

    // ---- start, stop and vary: what they are now, and their controls ----

    fn chips(&mut self, ui: &mut Ui, w: f32) {
        let sequence = self.p().mode == Mode::Sequence;
        let p = self.p();
        let start = say_start(&p.start);
        let stop = say_stop(&p.stop, sequence);
        let vary = say_vary(&p.vary);
        let drop = |ui: &mut Ui, caption: &str, value: Option<String>, normal: &str, add: &mut dyn FnMut(&mut Ui)| {
            let r = chip(ui, caption, value.as_deref().unwrap_or(normal), value.is_some(), w);
            let r = if let Some(v) = value { r.on_hover_text(v) } else { r };
            Popup::from_toggle_button_response(&r)
                .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .align(RectAlign::TOP_START)
                .gap(6.0)
                .width(236.0)
                .show(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    add(ui)
                });
        };
        drop(ui, "Start", start, "At once", &mut |ui| {
            let mut delay = (p.start.delay_ms > 0).then_some(p.start.delay_ms);
            limit(ui, "After a wait", &mut delay, 3000, |ui, v| {
                time(ui, v, 1, 88.0);
            });
            p.start.delay_ms = delay.unwrap_or(0);
            side_row(
                ui,
                |ui| {
                    let mut on = p.start.at_time.is_some();
                    if check(ui, &mut on, "At a time").changed() {
                        let t = chrono::Local::now() + chrono::Duration::minutes(5);
                        p.start.at_time = on.then(|| t.format("%H:%M:00").to_string());
                    }
                    &mut p.start.at_time
                },
                |ui, t| {
                    if let Some(t) = t {
                        let bad = parse_time(t).is_none();
                        let mut e = egui::TextEdit::singleline(t).desired_width(72.0).margin(Margin::symmetric(8, 6));
                        if bad {
                            e = e.text_color(palette(ui).danger);
                        }
                        ui.add(e).on_hover_text("24-hour time, such as 18:30:00");
                    }
                },
            );
        });
        drop(ui, "Stop", stop, "By hand", &mut |ui| {
            limit(ui, "After clicks", &mut p.stop.clicks, 100, |ui, v| {
                count(ui, v, 1..=1_000_000_000, "", 88.0);
            });
            if sequence {
                limit(ui, "After loops", &mut p.stop.loops, 10, |ui, v| {
                    count(ui, v, 1..=1_000_000_000, "", 88.0);
                });
            }
            limit(ui, "After time", &mut p.stop.after_ms, 60_000, |ui, v| {
                time(ui, v, 1, 88.0);
            });
            hint(ui, "Whichever comes first. The stop key always works.");
        });
        drop(ui, "Random", vary, "Off", &mut |ui| {
            let v = &mut p.vary;
            side_row(ui, |ui| ui.label("Timing"), |ui, _| {
                count(ui, &mut v.timing_pct, 0..=90, " %", 88.0).on_hover_text("Each wait is up to this much shorter or longer");
            });
            side_row(ui, |ui| ui.label("Hold time"), |ui, _| {
                count(ui, &mut v.hold_pct, 0..=90, " %", 88.0).on_hover_text("Each hold is up to this much shorter or longer");
            });
            side_row(ui, |ui| ui.label("Position"), |ui, _| {
                count(ui, &mut v.position_px, 0..=500, " px", 88.0).on_hover_text("Fixed spots land up to this far away");
            });
            hint(ui, "Each click differs by up to this much.");
        });
    }

    // ---- quick click ---------------------------------------------------

    fn quick(&mut self, ui: &mut Ui) {
        let at = self.p().quick.at;
        let q = &mut self.p().quick;
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(vec2(104.0, 150.0), Layout::top_down(Align::Center), |ui| {
                let name = mouse(ui, &mut q.button, vec2(84.0, 124.0));
                ui.label(RichText::new(name).small().color(palette(ui).muted));
            });
            ui.add_space(10.0);
            ui.vertical(|ui| {
                let w = ui.available_width();
                choice(ui, &mut q.kind, &[(QuickKind::Single, "Click"), (QuickKind::Double, "Double"), (QuickKind::Hold, "Hold")], w);
                ui.add_space(4.0);
                if q.kind == QuickKind::Hold {
                    let half = (w - 8.0) / 2.0;
                    ui.horizontal_top(|ui| {
                        ui.add_enabled_ui(!q.hold_forever, |ui| {
                            labelled(ui, "Hold for", |ui| big_time(ui, &mut q.hold_ms, 1, half));
                            labelled(ui, "Let go for", |ui| big_time(ui, &mut q.hold_gap_ms, 0, half));
                        });
                    });
                    check(ui, &mut q.hold_forever, "Hold until stopped");
                } else {
                    labelled(ui, "Every", |ui| big_time(ui, &mut q.interval_ms, 1, w));
                    hint(ui, say_rate(q));
                }
            });
        });
        ui.add_space(4.0);
        let new = self.place(ui, Picking::Quick, at, true);
        self.p().quick.at = new;
    }

    /// The quick click as the first step of a sequence.
    fn quick_as_step(&mut self) {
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
        self.add_step(s);
    }

    // ---- sequence ------------------------------------------------------

    fn sequence(&mut self, ui: &mut Ui, live: Option<usize>, busy: bool) {
        // The list and the map show the running step, so they don't fade.
        let watch = |ui: &mut Ui, add: &mut dyn FnMut(&mut Ui)| {
            ui.scope(|ui| {
                ui.visuals_mut().disabled_alpha = 1.0;
                ui.add_enabled_ui(!busy, add);
            });
        };
        if live != self.shown_live {
            self.shown_live = live;
            self.reveal = live.or(self.reveal);
        }
        let n = self.p().steps.len();
        self.selected = self.selected.min(n.saturating_sub(1));

        let side = Frame::new().inner_margin(Margin { right: 16, ..Default::default() });
        Panel::left("steps").resizable(false).exact_size(296.0).frame(side).show_separator_line(false).show(ui, |ui| {
            ui.add_enabled_ui(!busy, |ui| self.add_tiles(ui));
            ui.add_space(2.0);
            if n == 0 {
                ui.add_space(8.0);
                heading(ui, "No steps yet");
                let (spot, record) = (self.lib.settings.spot_key.label(), self.lib.settings.record_key.label());
                hint(ui, format!("Point at each place in turn and press {spot}, or press {record} and do it once yourself."));
                ui.add_space(4.0);
                if ui.add_enabled(!busy, Btn::new("Start from my quick click")).clicked() {
                    self.quick_as_step();
                }
                return;
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                watch(ui, &mut |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let rows: Vec<egui::Response> = (0..n).map(|i| self.step_row(ui, i, live)).collect();
                    if let Some(r) = self.reveal.take().and_then(|i| rows.get(i)) {
                        r.scroll_to_me(live.map(|_| Align::Center));
                    }
                    self.reorder(ui, &rows);
                });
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
            // Extra height goes to the map once the controls below have enough.
            let h = (ui.available_height() - 204.0).clamp(96.0, 320.0);
            watch(ui, &mut |ui| {
                if let Some(i) = map(ui, &self.screens, &pins, Some(self.selected), live, h) {
                    self.selected = i;
                    self.reveal = Some(i);
                    self.picking = None;
                }
            });
            ui.add_space(4.0);
            if self.selected < self.p().steps.len() {
                ScrollArea::vertical().id_salt("editor").auto_shrink(false).show(ui, |ui| {
                    ui.add_enabled_ui(!busy, |ui| self.editor(ui));
                });
            }
        });
    }

    fn add_tiles(&mut self, ui: &mut Ui) {
        let c = self.middle();
        let kinds = [
            ("Click", "Add a click, or a click and hold", Step::click(Some(c))),
            ("Drag", "Add a drag from one place to another", Step::drag(c, Point { x: c.x + 200, ..c })),
            ("Scroll", "Add a turn of the wheel", Step::scroll(None)),
            ("Key", "Add a key press", Step::key(Key::Space)),
            ("Wait", "Add a pause", Step::wait()),
        ];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.0;
            let w = (ui.available_width() - 26.0) / 5.0;
            for (word, tip, step) in kinds {
                if tile(ui, Icon::of(&step.action), word, w).on_hover_text(tip).clicked() {
                    let pick = step.point().is_some();
                    self.add_step(step);
                    if pick {
                        self.picking = Some(Picking::Step(self.selected));
                    }
                }
            }
        });
    }

    /// Drag a step up or down the list to change when it happens.
    fn reorder(&mut self, ui: &mut Ui, rows: &[egui::Response]) {
        let Some(from) = self.dragging.filter(|i| *i < rows.len()) else { return };
        let Some(y) = ui.input(|i| i.pointer.interact_pos()).map(|p| p.y) else { return };
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        // The gap the step would drop into: 0 is above the first row.
        let gap = rows.iter().filter(|r| r.rect.center().y < y).count();
        let edge = if gap < rows.len() { rows[gap].rect.top() - 1.0 } else { rows[gap - 1].rect.bottom() + 1.0 };
        let moves = gap != from && gap != from + 1;
        if moves {
            ui.painter().hline(rows[0].rect.x_range(), edge, egui::Stroke::new(2.0, palette(ui).accent));
        }
        let view = ui.clip_rect();
        if y < view.top() + 20.0 || y > view.bottom() - 20.0 {
            ui.scroll_with_delta(vec2(0.0, if y < view.center().y { 6.0 } else { -6.0 }));
            ui.ctx().request_repaint();
        }
        if !ui.input(|i| i.pointer.primary_down()) {
            self.dragging = None;
            if moves {
                let to = if gap > from { gap - 1 } else { gap };
                let s = self.p().steps.remove(from);
                self.p().steps.insert(to, s);
                self.selected = to;
            }
        }
    }

    fn step_tools(&mut self, ui: &mut Ui) {
        let (i, n) = (self.selected, self.p().steps.len());
        ui.spacing_mut().item_spacing.x = 0.0;
        if icon_button(ui, i > 0, Icon::Up, "Move earlier").clicked() {
            self.p().steps.swap(i, i - 1);
            self.selected -= 1;
        } else if icon_button(ui, i + 1 < n, Icon::Down, "Move later").clicked() {
            self.p().steps.swap(i, i + 1);
            self.selected += 1;
        } else if icon_button(ui, true, Icon::Copy, "Make a copy below").clicked() {
            let s = self.p().steps[i].clone();
            self.add_step(s);
        } else if icon_button(ui, true, Icon::Delete, "Delete this step").clicked() {
            self.p().steps.remove(i);
            self.selected = i.min(n.saturating_sub(2));
            self.picking = None;
        }
    }

    fn step_row(&mut self, ui: &mut Ui, i: usize, live: Option<usize>) -> egui::Response {
        let pal = palette(ui);
        let on = self.selected == i;
        let s = self.p().steps[i].clone();
        let (title, detail) = describe(&s);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6.0, 42.0), egui::Sense::click_and_drag());
        if ui.is_rect_visible(rect) {
            let fill = if on { pal.tint } else if resp.hovered() { pal.surface } else { egui::Color32::TRANSPARENT };
            let paint = ui.painter_at(rect);
            paint.rect_filled(rect, 8.0, fill);
            let dim = if self.dragging == Some(i) { 0.4 } else { 1.0 };
            let ink = if s.enabled { pal.text } else { pal.muted.gamma_multiply(0.7) }.gamma_multiply(dim);
            let lit = live == Some(i);
            let badge = egui::Rect::from_center_size(rect.left_center() + vec2(21.0, 0.0), vec2(26.0, 26.0));
            paint.rect_filled(badge, 7.0, if lit { pal.accent } else { pal.field });
            let color = if lit { pal.on_accent } else if on && s.enabled { pal.accent } else { ink };
            Icon::of(&s.action).paint(&paint, badge.shrink(5.0), color);
            let x = rect.left() + 44.0;
            line(&paint, egui::pos2(x, rect.top() + 4.0), rect.width() - 74.0, &title, semibold(13.5), ink);
            line(&paint, egui::pos2(x, rect.top() + 22.0), rect.width() - 74.0, &detail, egui::FontId::proportional(12.0), pal.muted);
            paint.text(rect.right_center() - vec2(12.0, 0.0), egui::Align2::RIGHT_CENTER, i + 1, semibold(12.0), pal.muted);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListBoxOption, ui.is_enabled(), on, format!("{}. {title}", i + 1)));
        if resp.clicked() || resp.drag_started() {
            self.selected = i;
            self.picking = None;
        }
        if resp.drag_started() {
            self.dragging = Some(i);
        }
        resp
    }

    fn editor(&mut self, ui: &mut Ui) {
        let i = self.selected;
        let mut s = self.p().steps[i].clone();
        let mut tools = false;
        ui.horizontal(|ui| {
            heading(ui, &format!("Step {}", i + 1));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.allocate_ui_with_layout(vec2(4.0 * H, H), Layout::left_to_right(Align::Center), |ui| {
                    let before = (self.selected, self.p().steps.len());
                    self.step_tools(ui);
                    tools = before != (self.selected, self.p().steps.len());
                });
                check(ui, &mut s.enabled, "On").on_hover_text("Steps that are off are skipped");
                let w = ui.available_width();
                ui.add(egui::TextEdit::singleline(&mut s.name).hint_text("Name").desired_width((w - 20.0).max(40.0)).margin(Margin::symmetric(8, 6)));
            });
        });
        // The list has changed under this step, so what was copied is out of date.
        if tools {
            ui.ctx().request_repaint();
            return;
        }
        ui.add_space(2.0);
        let w = ((ui.available_width() - 24.0) / 4.0).max(60.0);
        let presses = &[(Press::Tap, "Press"), (Press::Down, "Keep down"), (Press::Up, "Let go")];
        match &mut s.action {
            Action::Click { at, .. } | Action::Scroll { at, .. } => *at = self.place(ui, Picking::Step(i), *at, true),
            Action::Drag { from, to, .. } => {
                ui.horizontal(|ui| {
                    labelled(ui, "From", |ui| *from = self.place(ui, Picking::Step(i), Some(*from), false).unwrap_or(*from));
                    ui.add_space(8.0);
                    labelled(ui, "To", |ui| *to = self.place(ui, Picking::DragEnd(i), Some(*to), false).unwrap_or(*to));
                });
            }
            Action::Key { key, press, .. } => {
                ui.horizontal(|ui| {
                    self.key_button(ui, Asking::Step(i), *key);
                    choice(ui, press, presses, 0.0);
                });
            }
            Action::Wait => {}
        }
        match &mut s.action {
            Action::Click { button, press, .. } => {
                ui.horizontal(|ui| {
                    choice(ui, button, BUTTONS, 0.0);
                    choice(ui, press, presses, 0.0);
                });
            }
            Action::Drag { button, .. } => choice(ui, button, BUTTONS, 0.0),
            Action::Scroll { amount, .. } => {
                let (mut down, mut n) = (*amount >= 0, amount.unsigned_abs());
                ui.horizontal(|ui| {
                    choice(ui, &mut down, &[(false, "Up"), (true, "Down")], 0.0);
                    let unit = if n == 1 { " notch" } else { " notches" };
                    count(ui, &mut n, 1..=1000, unit, 104.0);
                });
                *amount = if down { n as i32 } else { -(n as i32) };
            }
            Action::Key { .. } | Action::Wait => {}
        }
        ui.horizontal_top(|ui| {
            match &mut s.action {
                Action::Click { press: Press::Tap, hold_ms, .. } | Action::Key { press: Press::Tap, hold_ms, .. } => {
                    labelled(ui, "Hold for", |ui| time(ui, hold_ms, 1, w));
                }
                Action::Drag { duration_ms, .. } => {
                    labelled(ui, "Take", |ui| time(ui, duration_ms, 10, w));
                }
                Action::Scroll { duration_ms, .. } => {
                    labelled(ui, "Take", |ui| time(ui, duration_ms, 0, w));
                }
                _ => {}
            }
            if s.action != Action::Wait {
                labelled(ui, "Repeat", |ui| count(ui, &mut s.repeat, 1..=1_000_000, " ×", w));
                if s.repeat > 1 {
                    labelled(ui, "Every", |ui| time(ui, &mut s.gap_ms, 0, w)).on_hover_text("Pause between repeats");
                }
            }
            labelled(ui, if s.action == Action::Wait { "Wait for" } else { "Then wait" }, |ui| time(ui, &mut s.delay_ms, 0, w));
        });
        match s.action {
            Action::Click { press: Press::Down, .. } | Action::Key { press: Press::Down, .. } => {
                hint(ui, "Stays down through the next steps, until a “Let go” step or the end of the loop.")
            }
            Action::Click { press: Press::Up, .. } | Action::Key { press: Press::Up, .. } => hint(ui, "Lets go of what an earlier step kept down."),
            _ => {}
        }
        // `place` may have been answered this frame; the list is still the same.
        if let Some(slot) = self.p().steps.get_mut(i) {
            *slot = s;
        }
    }

    // ---- bottom bar ----------------------------------------------------

    fn bottom(&mut self, ui: &mut Ui, busy: bool) {
        // By the room there is, not the mode: the window may not have widened.
        let wide = ui.available_width() > 680.0;
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        if wide {
            self.status(ui, 20.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| self.chips(ui, 124.0));
                ui.add_space(8.0);
                self.go(ui);
            });
        } else {
            let w = (ui.available_width() - 16.0) / 3.0;
            ui.horizontal(|ui| ui.add_enabled_ui(!busy, |ui| self.chips(ui, w)));
            self.status(ui, 34.0);
            ui.horizontal(|ui| self.go(ui));
        }
    }

    /// The two big buttons.
    fn go(&mut self, ui: &mut Ui) {
        let pal = palette(ui);
        let (running, recording) = (self.hub.running().is_some(), self.hub.is_recording());
        let (run, record) = (self.lib.settings.run_key.label(), self.lib.settings.record_key.label());
        let small = vec2(132.0, 46.0);
        let large = vec2(ui.available_width() - small.x - 8.0, 46.0);
        if running {
            if big_button(ui, large, "Stop", run, pal.danger, pal.on_danger).clicked() {
                self.hub.stop();
            }
        } else {
            ui.add_enabled_ui(!recording, |ui| {
                if big_button(ui, large, "Start", run, pal.accent, pal.on_accent).clicked() {
                    self.hub.run(true);
                }
            });
        }
        if recording {
            if big_button(ui, small, "Finish", record, pal.danger, pal.on_danger).clicked() {
                self.hub.record_stop(true);
            }
        } else {
            ui.add_enabled_ui(!running, |ui| {
                let r = big_button(ui, small, "Record", record, pal.field, pal.text);
                if r.on_hover_text("Watch what you do and turn it into steps").clicked() {
                    self.note = None;
                    self.hub.record_start();
                }
            });
        }
    }

    /// One line that says what is going on, or what to do next.
    fn status(&mut self, ui: &mut Ui, h: f32) {
        let pal = palette(ui);
        let strip = vec2(ui.available_width(), h);
        let big = |t: String| RichText::new(t).font(semibold(14.5));
        let small = |t: String| RichText::new(t).font(egui::FontId::proportional(13.0)).color(pal.muted);
        let mut undo = false;
        let text = if let Some(c) = self.hub.running() {
            ui.ctx().request_repaint_after(Duration::from_millis(60));
            let begins = c.begins.lock().unwrap().unwrap_or_else(Instant::now);
            let now = Instant::now();
            if now < begins {
                big(say_countdown((begins - now).as_secs() + 1))
            } else {
                let s = (now - begins).as_secs();
                let clicks = c.clicks.load(SeqCst);
                let mut t = format!("{clicks} {}  ·  {}:{:02}", if clicks == 1 { "click" } else { "clicks" }, s / 60, s % 60);
                if self.p().mode == Mode::Sequence {
                    t = format!("Loop {}  ·  {t}", c.loops.load(SeqCst) + 1);
                }
                big(t)
            }
        } else if self.hub.is_recording() {
            ui.ctx().request_repaint_after(Duration::from_millis(100));
            let n = self.hub.recorded_so_far();
            big(format!("Recording  ·  {n} {}", if n == 1 { "press" } else { "presses" })).color(pal.danger)
        } else if self.picking.is_some() {
            let key = self.lib.settings.spot_key.label();
            big(format!("Point at the spot and press {key}. Esc cancels.")).color(pal.accent)
        } else if let Some((t, bad)) = self.note.clone() {
            undo = self.removed.is_some() && !bad;
            small(t).color(if bad { pal.danger } else { pal.text })
        } else {
            let key = self.lib.settings.spot_key.label();
            let fn_key = if cfg!(target_os = "macos") { " On a MacBook, hold fn as well." } else { "" };
            small(match self.p().mode {
                Mode::Quick => format!("To click one fixed spot, point at it and press {key}.{fn_key}"),
                Mode::Sequence => format!("Point anywhere and press {key} to add a click there.{fn_key}"),
            })
        };
        ui.allocate_ui_with_layout(strip, Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_size(strip);
            if undo && ui.add(Btn::new("Undo").min_size(vec2(0.0, 20.0))).clicked() {
                let (i, p) = self.removed.take().expect("just checked");
                self.lib.profiles.insert(i.min(self.lib.profiles.len()), p);
                self.open(i);
                self.note = None;
            }
            ui.add(egui::Label::new(text).wrap());
        });
    }

    fn settings(&mut self, ctx: &egui::Context) {
        let r = egui::Modal::new(egui::Id::unique("settings")).frame(Frame::popup(&ctx.global_style()).inner_margin(18)).show(ctx, |ui| {
            ui.set_width(364.0);
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                ui.heading("Settings");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Done").clicked() {
                        self.settings_open = false;
                    }
                });
            });
            ui.add_space(2.0);
            let s = self.lib.settings.clone();
            hint(ui, "Shortcuts work in any app. Click one, then press the new key.");
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                labelled(ui, "Start and stop", |ui| self.key_button(ui, Asking::Run, s.run_key));
                labelled(ui, "Record", |ui| self.key_button(ui, Asking::Record, s.record_key));
                labelled(ui, "Mark a spot", |ui| self.key_button(ui, Asking::Spot, s.spot_key));
            });
            ui.add_space(4.0);
            let s = &mut self.lib.settings;
            check(ui, &mut s.hold_to_run, "Only run while the start key is held down");
            check(ui, &mut s.on_top, "Keep on top of other windows");
            check(ui, &mut s.minimise, "Minimise while running");
            ui.add_space(4.0);
            let w = ui.available_width();
            choice(ui, &mut s.look, &[(Look::System, "Match my system"), (Look::Light, "Light"), (Look::Dark, "Dark")], w);
            ui.add_space(2.0);
            if ui.button("Reset to defaults").clicked() {
                self.lib.settings = Settings::default();
            }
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

    /// Resizes the window when what it shows changes, and keeps it on screen.
    fn fit(&mut self, ctx: &egui::Context) {
        let now = (self.p().mode, self.trusted);
        let was = std::mem::replace(&mut self.sized_for, now);
        if was == now {
            return;
        }
        let v = ctx.input(|i| i.viewport().clone());
        if let Some(r) = v.inner_rect
            && (r.size() - window_size(was.0, was.1)).abs().max_elem() > 2.0
        {
            self.sizes[was.0 as usize] = Some(r.size());
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(least_size(now.0, now.1)));
        if v.maximized == Some(true) || v.fullscreen == Some(true) {
            return;
        }
        let want = self.sizes[now.0 as usize].unwrap_or(window_size(now.0, now.1));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(want));
        let (Some(outer), Some(inner)) = (v.outer_rect, v.inner_rect) else { return };
        // Screens are in pixels, except on a Mac where both use points.
        let k = if cfg!(target_os = "macos") { 1.0 } else { ctx.pixels_per_point() };
        let c = outer.center() * k;
        let Some(s) = self.screens.iter().find(|s| {
            egui::Rect::from_min_size(egui::pos2(s.x as f32, s.y as f32), vec2(s.w as f32, s.h as f32)).contains(c)
        }) else {
            return;
        };
        let size = want + outer.size() - inner.size();
        let (right, bottom) = ((s.x + s.w) as f32 / k, (s.y + s.h) as f32 / k);
        let to = egui::pos2(
            outer.left().min(right - size.x).max(s.x as f32 / k),
            outer.top().min(bottom - size.y).max(s.y as f32 / k),
        );
        if to != outer.min {
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(to));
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

fn say_start(s: &Start) -> Option<String> {
    match (&s.at_time, s.delay_ms) {
        (None, 0) => None,
        (None, ms) => Some(format!("After {}", say_ms(ms))),
        (Some(t), ms) => {
            let t = t.strip_suffix(":00").filter(|t| t.len() == 5).unwrap_or(t);
            Some(if ms == 0 { format!("At {t}") } else { format!("At {t} + {}", say_ms(ms)) })
        }
    }
}
fn say_stop(s: &Stop, sequence: bool) -> Option<String> {
    let many = |n: u64, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
    let all: Vec<String> = [
        s.clicks.map(|n| many(n, "click")),
        s.loops.filter(|_| sequence).map(|n| many(n, "loop")),
        s.after_ms.map(say_ms),
    ]
    .into_iter()
    .flatten()
    .collect();
    (!all.is_empty()).then(|| format!("After {}", all.join(" or ")))
}
fn say_vary(v: &Vary) -> Option<String> {
    let mut all = vec![];
    match (v.timing_pct, v.hold_pct) {
        (0, 0) => {}
        (a, b) if a == b || b == 0 => all.push(format!("{a} %")),
        (0, b) => all.push(format!("{b} %")),
        (a, b) => all.push(format!("{a}/{b} %")),
    }
    if v.position_px > 0 {
        all.push(format!("{} px", v.position_px));
    }
    (!all.is_empty()).then(|| format!("± {}", all.join(", ")))
}
fn say_rate(q: &Quick) -> String {
    let rate = 1000.0 / q.interval_ms.max(1) as f64;
    let (n, per) = if rate >= 1.0 { (rate, "second") } else { (rate * 60.0, "minute") };
    let n = format!("{n:.1}");
    let n = n.trim_end_matches(".0");
    let what = if q.kind == QuickKind::Double { "double click" } else { "click" };
    format!("{n} {what}{} a {per}", if n == "1" { "" } else { "s" })
}
fn say_countdown(secs: u64) -> String {
    if secs >= 3600 {
        format!("Starts in {} h {} min", secs / 3600, secs % 3600 / 60)
    } else if secs >= 60 {
        format!("Starts in {} min {} s", secs / 60, secs % 60)
    } else {
        format!("Starts in {secs}. Put the pointer in place.")
    }
}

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
            (cap(format!("{}click and hold", b(button).to_lowercase())), format!("{} {}", say_ms(*hold_ms), place(at)))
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
        detail = if detail.is_empty() { "then wait".into() } else { detail + "  ·  wait" };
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
            Panel::top("permission").exact_size(76.0).frame(Frame::new().fill(pal.tint).inner_margin(Margin::symmetric(16, 10))).show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    if ui.button("Open settings").clicked() {
                        platform::ask_permission();
                    }
                    ui.add(egui::Label::new("Turn Clickreel on under Privacy & Security > Accessibility so it can click for you.").wrap());
                });
            });
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        let plain = Frame::new().fill(pal.bg);
        let top = plain.inner_margin(Margin { left: 16, right: 12, top: 10, bottom: 6 });
        Panel::top("top").frame(top).show_separator_line(false).show(ui, |ui| ui.add_enabled_ui(!busy, |ui| self.top(ui)));
        let bar = Frame::new().fill(pal.surface).inner_margin(Margin::symmetric(16, 12));
        // Each mode has its own, so that neither starts at the other's height.
        let id = if self.p().mode == Mode::Quick { "bottom" } else { "bottom wide" };
        Panel::bottom(id).frame(bar).show(ui, |ui| self.bottom(ui, busy));
        egui::CentralPanel::default().frame(plain.inner_margin(Margin { left: 16, right: 16, top: 4, bottom: 10 })).show(ui, |ui| {
            match self.p().mode {
                Mode::Quick => {
                    ui.add_enabled_ui(!busy, |ui| self.quick(ui));
                }
                Mode::Sequence => self.sequence(ui, live, busy),
            }
        });
        self.fit(&ctx);
        if self.settings_open {
            self.settings(&ctx);
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.hub.shut_down();
        self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chips_say_what_is_set() {
        let start = |at: Option<&str>, delay_ms| say_start(&Start { at_time: at.map(Into::into), delay_ms }).unwrap_or_default();
        assert_eq!(start(None, 0), "");
        assert_eq!(start(None, 3000), "After 3 s");
        assert_eq!(start(Some("18:30:00"), 0), "At 18:30");
        assert_eq!(start(Some("18:30:05"), 500), "At 18:30:05 + 500 ms");

        let stop = Stop { clicks: Some(1), loops: Some(10), after_ms: Some(60_000) };
        assert_eq!(say_stop(&stop, true).unwrap(), "After 1 click or 10 loops or 1 min");
        // A quick click has no loops, so a loop limit must not be shown there.
        assert_eq!(say_stop(&Stop { loops: Some(10), ..Stop::default() }, false), None);

        let vary = |timing_pct, hold_pct, position_px| say_vary(&Vary { timing_pct, hold_pct, position_px }).unwrap_or_default();
        assert_eq!(vary(0, 0, 0), "");
        assert_eq!(vary(10, 0, 3), "± 10 %, 3 px");
        assert_eq!(vary(10, 20, 0), "± 10/20 %");
    }
}
