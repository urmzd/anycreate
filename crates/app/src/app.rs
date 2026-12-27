//! The window: the script on the left, the picture on the right, time below.

use crate::{
    code,
    engine::{Engine, Event, folder},
    player::Player,
    theme,
    timeline::{self, View, Wave, clock},
};
use anycreate_core::{Film, LIB, ScriptError, Shelf};
use anycreate_render::{Problem, export::Report};
use anyhow::{Context as _, Result};
use eframe::egui::{
    self, Align, Align2, Button, CentralPanel, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Panel, Popup, PopupCloseBehavior, Pos2, Rect, RichText,
    ScrollArea, Sense, Shape, Stroke, TextEdit, Ui, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, channel},
    },
    time::{Duration, Instant},
};

const EDITOR: &str = "script";
/// Wait this long after the last key before the script runs.
const REST: Duration = Duration::from_millis(120);

enum Export {
    Running { part: f32, stop: Arc<AtomicBool> },
    Done(Report),
    Failed(String),
}

pub struct App {
    path: PathBuf,
    text: String,
    /// The text on disk, as far as the editor knows.
    saved: String,
    /// Another program changed the file while there were changes here.
    theirs: Option<String>,
    engine: Engine,
    film: Option<Arc<Film>>,
    files: Vec<PathBuf>,
    /// The library, and the packs that this film can import.
    shelf: Shelf,
    error: Option<ScriptError>,
    problems: Vec<Problem>,
    sound_error: Option<String>,
    peaks: Vec<f32>,
    sounds: Vec<Wave>,
    picture: Option<(egui::TextureId, [u32; 2])>,
    /// The last picture that was asked for: frame, size, film.
    asked: Option<(i64, [u32; 2], usize)>,
    now: f64,
    playing: bool,
    player: Player,
    edited: Option<Instant>,
    /// Characters before the cursor.
    cursor: usize,
    /// Put the cursor here on the next frame, and scroll to it.
    go: Option<usize>,
    view: View,
    search: String,
    export: Option<Export>,
    changes: Receiver<PathBuf>,
    _watcher: Option<notify::RecommendedWatcher>,
    leaving: bool,
    save_error: Option<String>,
    /// Pictures that came back from the engine, to measure playback.
    shown: u64,
    /// The picture is the last one that the window asked for.
    current: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, path: &Path, at: f64) -> Result<Self> {
        theme::apply(&cc.egui_ctx);
        let state = cc.wgpu_render_state.as_ref().context("The window has no GPU")?;
        let text = std::fs::read_to_string(path).with_context(|| format!("Cannot read {}", path.display()))?;
        let engine = Engine::new(&cc.egui_ctx, state, path);
        engine.run(&text);
        let (send, changes) = channel();
        let ctx = cc.egui_ctx.clone();
        let watcher = watch(&folder(path), move |p| {
            let _ = send.send(p);
            ctx.request_repaint();
        });
        Ok(Self {
            path: path.to_path_buf(),
            saved: text.clone(),
            text,
            theirs: None,
            engine,
            film: None,
            files: vec![],
            shelf: Shelf::open(&folder(path)),
            error: None,
            problems: vec![],
            sound_error: None,
            peaks: vec![],
            sounds: vec![],
            picture: None,
            asked: None,
            now: at,
            playing: false,
            player: Player::default(),
            edited: None,
            cursor: 0,
            go: None,
            view: View { from: 0.0, length: 0.0 },
            search: String::new(),
            export: None,
            changes,
            _watcher: watcher,
            leaving: false,
            save_error: None,
            shown: 0,
            current: false,
        })
    }

    // ---------- For tests and captures ----------
    pub fn text(&self) -> &str {
        &self.text
    }
    pub fn now(&self) -> f64 {
        self.now
    }
    pub fn is_playing(&self) -> bool {
        self.playing
    }
    pub fn error(&self) -> Option<&ScriptError> {
        self.error.as_ref()
    }
    pub fn film(&self) -> Option<&Film> {
        self.film.as_deref()
    }
    pub fn pictures_shown(&self) -> u64 {
        self.shown
    }
    pub fn line_of_cursor(&self) -> u32 {
        self.line()
    }
    /// The picture on screen belongs to the script and the moment.
    pub fn settled(&self) -> bool {
        self.edited.is_none() && self.current && !self.playing
    }

    fn dirty(&self) -> bool {
        self.text != self.saved
    }

    fn name(&self) -> String {
        self.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned())
    }

    fn save(&mut self) {
        // Write beside the file, then swap, so a crash never leaves half a script.
        let beside = self.path.with_extension("js.part");
        match std::fs::write(&beside, &self.text).and_then(|()| std::fs::rename(&beside, &self.path)) {
            Ok(()) => {
                self.saved = self.text.clone();
                self.theirs = None;
                self.save_error = None;
            }
            Err(e) => self.save_error = Some(format!("The script is not saved: {e}")),
        }
    }

    fn play(&mut self, on: bool) {
        let Some(film) = &self.film else { return };
        self.playing = on;
        if on {
            if self.now >= film.duration - 1.5 / film.fps {
                self.now = 0.0;
            }
            self.player.play(self.now);
        } else {
            self.player.pause();
            self.now = film.seconds(film.frame_at(self.now));
        }
    }

    fn seek(&mut self, to: f64) {
        let Some(film) = &self.film else { return };
        self.now = film.seconds(film.frame_at(to));
        if self.playing {
            self.player.play(self.now);
        }
    }

    fn step(&mut self, frames: i64) {
        if self.playing {
            self.play(false);
        }
        if let Some(film) = self.film.clone() {
            self.now = film.seconds((film.frame_at(self.now) + frames).clamp(0, film.frames() - 1));
            timeline::follow(&mut self.view, self.now, film.duration);
        }
    }

    fn start_export(&mut self) {
        let Some(film) = self.film.clone() else { return };
        if matches!(self.export, Some(Export::Running { .. })) || self.error.is_some() {
            return;
        }
        let out = folder(&self.path).join("exports").join(self.path.with_extension("mp4").file_name().unwrap_or_default());
        let stop = Arc::new(AtomicBool::new(false));
        self.engine.export(film, out, stop.clone());
        self.export = Some(Export::Running { part: 0.0, stop });
    }

    /// Puts a snippet after the statement that holds the cursor.
    fn insert(&mut self, snippet: &str) {
        let at = byte(&self.text, self.cursor);
        let end = code::statement_end(&self.shelf, &self.text, at);
        let mut piece = snippet.to_string();
        if end > 0 && !self.text[..end].ends_with('\n') {
            piece.insert(0, '\n');
        }
        piece.push('\n');
        self.text.insert_str(end, &piece);
        self.go = Some(self.text[..end + piece.len() - 1].chars().count());
        self.edited = Some(Instant::now());
    }

    // ---------- News from the engine and the disk ----------
    fn hear(&mut self) {
        while let Ok(event) = self.engine.events.try_recv() {
            match event {
                Event::Film { film, files } => {
                    if self.view.length <= 0.0 || self.film.as_ref().is_some_and(|f| f.duration != film.duration && self.view.length >= f.duration - 1e-6) {
                        self.view = View { from: 0.0, length: film.duration };
                    }
                    if !self.playing {
                        self.now = film.seconds(film.frame_at(self.now)); // the playhead rests on a whole frame of this film
                    }
                    self.error = None;
                    self.files = files;
                    self.film = Some(film);
                }
                Event::Failed(e) => self.error = Some(e),
                Event::Sound(Ok(sound)) => {
                    self.peaks = sound.as_ref().map_or(vec![], |s| even_peaks(&s.samples));
                    self.sounds = sound
                        .iter()
                        .flat_map(|s| &s.parts)
                        .map(|p| Wave {
                            name: p.name.clone(),
                            line: p.line,
                            file: p.file.clone(),
                            at: p.at,
                            to: p.to,
                            peaks: even_peaks(&p.samples[..((p.to - p.at) * anycreate_render::sound::RATE as f64) as usize * 2]),
                        })
                        .collect();
                    self.sound_error = None;
                    self.player.set_sound(sound);
                    // A change in the mix goes on without a gap. A first sound starts at the playhead.
                    if self.playing && self.player.misses_sound() {
                        self.player.play(self.now);
                    }
                }
                Event::Sound(Err(e)) => {
                    self.peaks.clear();
                    self.sounds.clear();
                    self.player.set_sound(None);
                    self.sound_error = Some(e);
                }
                Event::Frame { id, size, order, problems } => {
                    self.current = order == self.engine.orders;
                    self.picture = Some((id, size));
                    self.problems = problems;
                    self.shown += 1;
                }
                Event::Exporting(p) => {
                    if let Some(Export::Running { part, .. }) = &mut self.export {
                        *part = p;
                    }
                }
                Event::Exported(Ok(report)) => self.export = report.map(Export::Done),
                Event::Exported(Err(e)) => self.export = Some(Export::Failed(e)),
            }
        }
        let mut again = false;
        while let Ok(path) = self.changes.try_recv() {
            if same(&path, &self.path) {
                match std::fs::read_to_string(&self.path) {
                    Ok(t) if t == self.saved => {}
                    Ok(t) if t == self.text => self.saved = t,
                    Ok(t) if self.dirty() => self.theirs = Some(t),
                    Ok(t) => {
                        self.text = t.clone();
                        self.saved = t;
                        again = true;
                    }
                    Err(_) => {} // the file is between two saves of another program
                }
            } else if path.components().any(|c| c.as_os_str() == anycreate_core::packs::FOLDER) {
                self.shelf = Shelf::open(&folder(&self.path));
                again = true;
            } else if self.files.iter().any(|f| same(&path, f)) {
                again = true;
            } else if self.film.as_ref().is_some_and(|f| uses(f, &path, &folder(&self.path))) {
                self.engine.forget();
                self.asked = None;
                again = true;
            }
        }
        if again {
            self.engine.run(&self.text);
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let pressed = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if pressed(Modifiers::COMMAND, Key::S) {
            self.save();
        }
        if pressed(Modifiers::COMMAND, Key::E) {
            self.start_export();
        }
        if pressed(Modifiers::COMMAND, Key::Enter) {
            self.play(!self.playing);
        }
        if !ctx.egui_wants_keyboard_input() {
            if pressed(Modifiers::NONE, Key::Space) {
                self.play(!self.playing);
            }
            if pressed(Modifiers::NONE, Key::ArrowLeft) {
                self.step(-1);
            }
            if pressed(Modifiers::NONE, Key::ArrowRight) {
                self.step(1);
            }
            if pressed(Modifiers::NONE, Key::Home) {
                self.seek(0.0);
            }
            if pressed(Modifiers::NONE, Key::End) {
                self.seek(f64::MAX);
            }
        }
    }

    // ---------- Top ----------
    fn top(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(RichText::new(self.name()).size(15.0).strong());
            if self.dirty() {
                ui.label(RichText::new("Not saved").color(theme::QUIET)).on_hover_text("Save with Command S");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(Export::Running { part, stop }) = &self.export {
                    if ui.button("Stop").clicked() {
                        stop.store(true, Relaxed);
                    }
                    ui.label(RichText::new(format!("{:.0}%", part * 100.0)).font(theme::mono(12.5)).color(theme::MUTED));
                    let (r, _) = ui.allocate_exact_size(vec2(140.0, 4.0), Sense::hover());
                    ui.painter().rect_filled(r, 2.0, theme::LINE);
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * part, r.height())), 2.0, theme::ACCENT);
                    ui.label(RichText::new("Exporting").color(theme::MUTED));
                } else {
                    let ready = self.film.is_some() && self.error.is_none();
                    let button = Button::new(RichText::new("Export").color(theme::PAGE).strong()).fill(theme::TEXT).stroke(Stroke::NONE);
                    if ui.add_enabled(ready, button).on_hover_text("Command E").clicked() {
                        self.start_export();
                    }
                }
                self.add_menu(ui);
            });
        });
    }

    fn add_menu(&mut self, ui: &mut Ui) {
        let (r, button) = ui.allocate_exact_size(vec2(74.0, 30.0), Sense::click());
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Add"));
        let look = *ui.style().interact(&button);
        ui.painter().rect(r, look.corner_radius, look.weak_bg_fill, look.bg_stroke, egui::StrokeKind::Inside);
        ui.painter().text(r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, "Add", theme::sans(14.0), theme::TEXT);
        let c = r.right_center() - vec2(19.0, 0.0);
        ui.painter().line(vec![c + vec2(-4.0, -2.0), c + vec2(0.0, 2.0), c + vec2(4.0, -2.0)], Stroke::new(1.5, theme::MUTED));
        if button.clicked() {
            self.search.clear();
        }
        let mut chosen: Option<Pick> = None;
        Popup::menu(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside).width(480.0).show(|ui| {
            let find = ui.add(
                TextEdit::singleline(&mut self.search).hint_text("Find a layer or an effect").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 7)),
            );
            ui.ctx().accesskit_node_builder(find.id, |n| n.set_label("Find a layer or an effect"));
            if button.clicked() {
                find.request_focus();
            }
            let enter = find.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            let word = self.search.trim().to_lowercase();
            let mut first = None;
            ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (title, items) in menu(&self.shelf) {
                    let found: Vec<_> =
                        items.iter().filter(|i| word.is_empty() || i.name.to_lowercase().contains(&word) || i.about.to_lowercase().contains(&word)).collect();
                    if found.is_empty() {
                        continue;
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(title).size(12.5).color(theme::QUIET));
                    ui.add_space(2.0);
                    for item in found {
                        first.get_or_insert_with(|| item.pick());
                        if menu_row(ui, item) {
                            chosen = Some(item.pick());
                        }
                    }
                }
                if first.is_none() {
                    ui.add_space(8.0);
                    ui.label(RichText::new("Nothing has that name").color(theme::MUTED));
                }
            });
            if enter {
                chosen = first;
            }
            if chosen.is_some() {
                ui.close();
            }
        });
        if let Some((code, pack)) = chosen {
            self.insert(&code);
            if let Some((pack, name)) = pack {
                let (before, long) = (self.text.chars().count(), self.go);
                self.text = code::with_import(&self.text, &pack, &name);
                self.go = long.map(|g| g + self.text.chars().count() - before);
            }
        }
    }

    // ---------- Script ----------
    fn script(&mut self, ui: &mut Ui) {
        let id = Id::unique(EDITOR);
        let at = byte(&self.text, self.cursor);
        if ui.memory(|m| m.has_focus(id)) {
            // Tab gives two spaces, and a new line keeps the indent.
            let indent = code::indent(&self.text, at);
            ui.input_mut(|i| {
                for e in &mut i.events {
                    match e {
                        egui::Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none() => *e = egui::Event::Text("  ".into()),
                        egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } if modifiers.is_none() && !indent.is_empty() => {
                            *e = egui::Event::Paste(format!("\n{indent}"))
                        }
                        _ => {}
                    }
                }
            });
        }
        if let Some(go) = self.go.take() {
            let mut state = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            state.cursor.set_char_range(Some(CCursorRange::one(CCursor::new(go))));
            TextEdit::store_state(ui.ctx(), id, state);
            ui.memory_mut(|m| m.request_focus(id));
            self.cursor = go;
            ui.data_mut(|d| d.insert_temp(id.with("go"), true));
        }
        let lines = self.text.bytes().filter(|b| *b == b'\n').count() + 1;
        let gutter = 18.0 + 8.2 * (lines.max(10).ilog10() + 1) as f32;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let behind = ui.painter().add(Shape::Noop);
            let shelf = &self.shelf;
            let mut layouter = |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| ui.painter().layout_job(code::paint(shelf, text.as_str()));
            let out = TextEdit::multiline(&mut self.text)
                .id(id)
                .code_editor()
                .desired_width(f32::INFINITY)
                .min_size(ui.available_size())
                .frame(Frame::NONE.inner_margin(Margin { left: gutter as i8 + theme::EDGE, right: 24, top: 10, bottom: 40 }))
                .layouter(&mut layouter)
                .show(ui);
            ui.ctx().accesskit_node_builder(id, |n| n.set_label("Script"));
            if out.response.changed() {
                self.edited = Some(Instant::now());
            }
            if let Some(range) = out.cursor_range {
                self.cursor = range.primary.index.into();
            }
            let line = self.line() as usize;
            let bad = self.error.as_ref().filter(|e| e.file.is_none()).and_then(|e| e.line).map(|l| l as usize);
            let mut shapes = vec![];
            for (i, row) in out.galley.rows.iter().enumerate() {
                let y = out.galley_pos.y + row.pos.y;
                let band = Rect::from_min_max(pos2(ui.clip_rect().left(), y), pos2(ui.clip_rect().right(), y + row.height()));
                if bad == Some(i + 1) {
                    shapes.push(Shape::rect_filled(band, 0.0, theme::DANGER.gamma_multiply(0.16)));
                } else if line == i + 1 {
                    shapes.push(Shape::rect_filled(band, 0.0, theme::CARD.gamma_multiply(0.8)));
                }
                let color = if bad == Some(i + 1) {
                    theme::DANGER
                } else if line == i + 1 {
                    theme::TEXT
                } else {
                    theme::QUIET
                };
                ui.painter().text(pos2(out.galley_pos.x - 14.0, band.center().y), Align2::RIGHT_CENTER, i + 1, theme::mono(12.0), color);
            }
            ui.painter().set(behind, Shape::Vec(shapes));
            if ui.data_mut(|d| d.remove_temp::<bool>(id.with("go"))).is_some() {
                let place = out.galley.pos_from_cursor(CCursor::new(self.cursor)).translate(out.galley_pos.to_vec2());
                let start = out.galley_pos.x - gutter - theme::EDGE as f32;
                ui.scroll_to_rect(Rect::from_min_max(pos2(start, place.top() - 60.0), pos2(start + 40.0, place.bottom() + 60.0)), None);
            }
        });
    }

    fn line(&self) -> u32 {
        self.text[..byte(&self.text, self.cursor)].matches('\n').count() as u32 + 1
    }

    /// Under the script: what is wrong, or what the function at the cursor can do.
    fn help(&mut self, ui: &mut Ui) {
        if let Some(theirs) = self.theirs.clone() {
            ui.label(RichText::new(format!("Another program changed {}.", self.name())).color(theme::DANGER));
            ui.horizontal(|ui| {
                if ui.button("Load their version").clicked() {
                    (self.text, self.saved) = (theirs.clone(), theirs);
                    self.theirs = None;
                    self.engine.run(&self.text);
                }
                if ui.button("Keep mine").clicked() {
                    self.saved = theirs_kept(&self.path, &self.saved);
                    self.theirs = None;
                }
            });
            return;
        }
        let trouble = self
            .save_error
            .clone()
            .map(|e| (e, None))
            .or_else(|| self.error.as_ref().map(|e| (e.to_string(), e.line.filter(|_| e.file.is_none()))))
            .or_else(|| self.problems.first().map(|p| (p.to_string(), p.line.filter(|_| p.file.is_none()))))
            .or_else(|| self.sound_error.clone().map(|e| (e, None)));
        if let Some((message, line)) = trouble {
            let label = ui.add(egui::Label::new(RichText::new(message).color(theme::DANGER)).wrap().sense(Sense::click()));
            if let Some(line) = line
                && label.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Go to the line").clicked()
            {
                self.go_to(line);
            }
            return;
        }
        ui.spacing_mut().interact_size.y = 18.0; // labels only: the rows can sit close together
        let at = byte(&self.text, self.cursor);
        let Some((call, option)) = code::call_at(&self.shelf, &self.text, at) else {
            ui.label(RichText::new("Put the cursor in a function to see its options.").color(theme::QUIET));
            return;
        };
        let found = self.shelf.find(call);
        let (about, options, pack) = found.map_or(("", vec![], None), |f| (f.about, f.options, f.pack));
        match option.and_then(|o| options.iter().find(|(n, _)| *n == o)) {
            Some((name, o)) => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(*name).font(theme::mono(13.0)));
                    ui.label(RichText::new(describe(o)).color(theme::MUTED));
                });
            }
            None => {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(call).font(theme::mono(13.0)).color(theme::CALL));
                    ui.label(RichText::new(about).color(theme::MUTED));
                    if let Some(p) = pack {
                        ui.label(RichText::new(format!("from {p}")).color(theme::QUIET));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(12.0, 3.0);
                    for (name, o) in options {
                        ui.add(egui::Label::new(RichText::new(name).font(theme::mono(12.0)).color(theme::QUIET)).sense(Sense::hover()))
                            .on_hover_text(describe(o));
                    }
                });
            }
        }
    }

    fn go_to(&mut self, line: u32) {
        let start = code::line_start(&self.text, line as usize).min(self.text.len());
        self.go = Some(self.text[..start].chars().count());
    }

    // ---------- Picture ----------
    fn picture(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let bar = 46.0;
        let room = Rect::from_min_max(all.min + vec2(20.0, 18.0), pos2(all.right() - 20.0, all.bottom() - bar));
        let Some(film) = self.film.clone() else {
            if self.error.is_some() {
                ui.painter().text(room.center(), Align2::CENTER_CENTER, "The picture shows when the script runs", theme::sans(14.0), theme::MUTED);
            }
            return;
        };
        let [w, h] = film.size.map(|v| v as f32);
        let k = (room.width() / w).min(room.height() / h).max(0.01);
        let place = Rect::from_center_size(room.center(), vec2(w, h) * k);
        let sharp = ui.ctx().pixels_per_point();
        let even = |v: f32, most: u32| (((v * sharp / 2.0).round() as u32) * 2).clamp(2, most);
        let size = [even(place.width(), film.size[0]), even(place.height(), film.size[1])];
        let ask = (film.frame_at(self.now), size, Arc::as_ptr(&film) as usize);
        if self.asked != Some(ask) {
            self.asked = Some(ask);
            self.engine.show(&film, ask.0, size);
            self.current = false;
        }
        if let Some((id, _)) = self.picture {
            ui.painter().image(id, place, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), egui::Color32::WHITE);
        }
        // A click on the picture plays it, and takes the keyboard away from the script
        let screen = ui.interact(place, ui.scope_id().with("picture"), Sense::click());
        if screen.clicked() {
            self.play(!self.playing);
        }

        let row = Rect::from_min_max(pos2(all.left(), all.bottom() - bar), all.max);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(Layout::left_to_right(Align::Center)));
        let time = format!("{} / {}", clock(self.now, 2), clock(film.duration, 2));
        let width = 34.0 + 10.0 + ui.painter().layout_no_wrap(time.clone(), theme::mono(13.0), theme::TEXT).size().x;
        ui.add_space((row.width() - width) / 2.0);
        let (r, button) = ui.allocate_exact_size(vec2(34.0, 30.0), Sense::click());
        button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, if self.playing { "Pause" } else { "Play" }));
        if button.hovered() || button.has_focus() {
            ui.painter().rect_filled(r, theme::RADIUS as f32, theme::CARD);
        }
        let c = r.center();
        if self.playing {
            for x in [-4.5, 4.5] {
                ui.painter().rect_filled(Rect::from_center_size(c + vec2(x, 0.0), vec2(4.0, 14.0)), 1.0, theme::TEXT);
            }
        } else {
            ui.painter().add(Shape::convex_polygon(vec![c + vec2(-5.0, -8.0), c + vec2(8.0, 0.0), c + vec2(-5.0, 8.0)], theme::TEXT, Stroke::NONE));
        }
        if button.on_hover_text("Command Enter, or Space outside the script").clicked() {
            self.play(!self.playing);
        }
        ui.label(RichText::new(time).font(theme::mono(13.0)));
    }

    /// The result of an export, over the picture until the person closes it.
    fn report(&mut self, ctx: &egui::Context, area: Rect) {
        let (title, lines, file) = match &self.export {
            Some(Export::Done(r)) => {
                let mut lines = vec![r.file.display().to_string(), format!("{} frames at {} in one second, made in {:.1} s", r.frames, r.fps, r.took)];
                if let (Some(l), Some(p)) = (r.loudness, r.peak) {
                    lines.push(format!("Sound: {l:.1} LUFS, highest peak {p:.1} dB"));
                }
                lines.extend(r.warnings.iter().cloned().chain(r.problems.iter().map(ToString::to_string)));
                (
                    if r.warnings.is_empty() && r.problems.is_empty() { "The film is ready" } else { "The film is ready, with problems" },
                    lines,
                    Some(r.file.clone()),
                )
            }
            Some(Export::Failed(e)) => ("The export failed", vec![e.clone()], None),
            _ => return,
        };
        let mut close = false;
        egui::Area::new(Id::unique("report")).fixed_pos(area.center_top() + vec2(0.0, 24.0)).pivot(Align2::CENTER_TOP).show(ctx, |ui| {
            Frame::new().fill(theme::CARD).stroke(Stroke::new(1.0, theme::LINE)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(16)).show(
                ui,
                |ui| {
                    ui.set_max_width((area.width() - 80.0).clamp(220.0, 460.0));
                    ui.label(RichText::new(title).size(15.0).strong());
                    for l in &lines {
                        ui.add(egui::Label::new(RichText::new(l).color(theme::MUTED)).wrap());
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if let Some(f) = &file
                            && ui.button("Open").clicked()
                        {
                            open(f);
                        }
                        close = ui.button("Close").clicked();
                    });
                },
            );
        });
        if close {
            self.export = None;
        }
    }

    /// Unsaved changes stop the window from closing.
    fn leave(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty() && !self.leaving {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leaving = true;
        }
        if !self.leaving {
            return;
        }
        egui::Modal::new(Id::unique("leave")).show(ctx, |ui| {
            ui.set_width(320.0);
            ui.label(RichText::new(format!("Save the changes to {}?", self.name())).size(15.0).strong());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    self.save();
                    if self.save_error.is_none() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    } else {
                        self.leaving = false;
                    }
                }
                if ui.button("Close without saving").clicked() {
                    self.saved = self.text.clone();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.button("Cancel").clicked() {
                    self.leaving = false;
                }
            });
        });
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.hear();
        self.keys(&ctx);
        if let Some(at) = self.edited {
            if at.elapsed() >= REST {
                self.edited = None;
                self.engine.run(&self.text);
            } else {
                ctx.request_repaint_after(REST.saturating_sub(at.elapsed()));
            }
        }
        if self.playing {
            let end = self.film.as_ref().map_or(0.0, |f| f.duration);
            self.now = self.player.now();
            if self.now >= end {
                self.now = end;
                self.play(false);
            } else {
                timeline::follow(&mut self.view, self.now, end);
            }
            ctx.request_repaint();
        }

        let edge = Margin::symmetric(theme::EDGE, 0);
        Panel::top("top").exact_size(48.0).resizable(false).frame(Frame::new().fill(theme::PAGE).inner_margin(edge)).show(ui, |ui| self.top(ui));
        let height = ui.available_height();
        Panel::bottom("time")
            .resizable(true)
            .default_size((height * 0.3).clamp(150.0, 340.0))
            .size_range(110.0..=height * 0.6)
            .frame(Frame::new().fill(theme::PAGE))
            .show(ui, |ui| {
                let Some(film) = self.film.clone() else {
                    ui.allocate_space(ui.available_size());
                    return;
                };
                let input = timeline::Input { film: &film, now: self.now, peaks: &self.peaks, sounds: &self.sounds, line: self.line() };
                let did = timeline::show(ui, &mut self.view, &input);
                ui.allocate_space(ui.available_size());
                if let Some((line, file)) = did.line
                    && file.is_none()
                {
                    self.go_to(line);
                }
                if let Some(t) = did.seek {
                    self.seek(t);
                }
            });
        let width = ui.available_width();
        Panel::left("script").resizable(true).default_size(width * 0.5).size_range(280.0..=width * 0.75).frame(Frame::new().fill(theme::WELL)).show(ui, |ui| {
            Panel::bottom("help")
                .resizable(false)
                .exact_size(88.0)
                .frame(Frame::new().fill(theme::PAGE).inner_margin(Margin::symmetric(theme::EDGE, 10)))
                .show(ui, |ui| {
                    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.help(ui));
                });
            CentralPanel::default().frame(Frame::new().fill(theme::WELL)).show(ui, |ui| self.script(ui));
        });
        let area = CentralPanel::default().frame(Frame::new().fill(theme::PAGE)).show(ui, |ui| self.picture(ui)).response.rect;
        self.report(&ctx, area);
        self.leave(&ctx);
    }
}

// ---------- The Add menu ----------
struct Item {
    name: String,
    about: String,
    code: String,
    pack: Option<String>,
}

/// The code to put in, and the pack and the name to import.
type Pick = (String, Option<(String, String)>);

impl Item {
    fn pick(&self) -> Pick {
        (self.code.clone(), self.pack.clone().map(|p| (p, self.name.clone())))
    }
}

fn menu(shelf: &Shelf) -> Vec<(String, Vec<Item>)> {
    let item = |name: &str, about: &str, code: String| Item { name: name.into(), about: about.into(), code, pack: None };
    let over = |snippet: &str| format!("adjustment({snippet});");
    let mut all = vec![("Layers".to_string(), LIB.layers.iter().map(|(n, l)| item(n, &l.about, l.snippet.clone())).collect::<Vec<_>>())];
    let packs = |all: &mut Vec<(String, Vec<Item>)>| {
        for p in &shelf.packs {
            let m = &p.manifest;
            let from = |i: Item| Item { pack: Some(m.name.clone()), ..i };
            let parts = m.parts.iter().map(|(n, i)| item(n, &i.about, i.snippet.clone()));
            let effects = m.effects.iter().map(|(n, i)| item(n, &i.about, over(&i.snippet)));
            let looks = m.looks.iter().map(|(n, l)| item(n, &l.about, over(&format!("{n}()"))));
            all.push((format!("Pack: {}", m.name), parts.chain(effects).chain(looks).map(from).collect()));
        }
    };
    packs(&mut all);
    all.push(("Effects over everything below".into(), LIB.effects.iter().map(|(n, e)| item(n, &e.about, over(&e.snippet))).collect()));
    all.push(("Looks".into(), LIB.looks.iter().map(|(n, l)| item(n, &l.about, format!("adjustment(look('{n}'));"))).collect()));
    let tools = ["audio", "voice", "beats", "marker"].iter().filter_map(|n| LIB.tools.get(n).map(|t| item(n, &t.about, t.snippet.clone())));
    all.push(("Time and sound".into(), tools.chain(LIB.tools.get("shader").map(|t| item("shader", &t.about, over(&t.snippet)))).collect()));
    all
}

/// Quiet sounds fill their row too. Only the shape matters in a timeline.
fn even_peaks(samples: &[f32]) -> Vec<f32> {
    let mut peaks = anycreate_render::sound::peaks(samples, 8000);
    let top = peaks.iter().fold(0.02f32, |m, p| m.max(*p));
    peaks.iter_mut().for_each(|p| *p /= top);
    peaks
}

fn menu_row(ui: &mut Ui, item: &Item) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Add {}", item.name)));
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, theme::RADIUS as f32, theme::ACCENT.gamma_multiply(0.18));
    }
    ui.painter().text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, &item.name, theme::mono(13.0), theme::TEXT);
    ui.painter_at(rect).text(rect.left_center() + vec2(118.0, 0.0), Align2::LEFT_CENTER, &item.about, theme::sans(13.0), theme::MUTED);
    r.clicked()
}

fn describe(o: &anycreate_core::Opt) -> String {
    let mut s = format!("{}.", o.about.trim_end_matches('.'));
    if !o.choices.is_empty() {
        s += &format!(" One of: {}.", o.choices.join(", "));
    }
    if !o.default.is_null() && o.default != serde_json::json!([]) {
        s += &format!(" Default: {}.", o.default.to_string().replace('"', "'"));
    }
    s
}

// ---------- Files ----------
fn byte(text: &str, chars: usize) -> usize {
    text.char_indices().nth(chars).map_or(text.len(), |(i, _)| i)
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn uses(film: &Film, path: &Path, root: &Path) -> bool {
    use anycreate_core::{Kind, Mask};
    let source = |s: &str| same(&root.join(s), path);
    film.audio.iter().any(|a| source(&a.source))
        || film.walk().iter().any(|(_, l)| {
            let own = matches!(&l.kind, Kind::Video { source: s, .. } | Kind::Image { source: s, .. } if source(s));
            own || matches!(&l.mask, Some(Mask::Matte { matte, .. }) if source(matte))
        })
}

/// The text on disk now, so "Keep mine" stays a change that is not saved.
fn theirs_kept(path: &Path, saved: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|_| saved.to_string())
}

fn watch(folder: &Path, tell: impl Fn(PathBuf) + Send + 'static) -> Option<notify::RecommendedWatcher> {
    use notify::{RecursiveMode, Watcher};
    let mut w = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        if let Ok(e) = event
            && !matches!(e.kind, notify::EventKind::Access(_))
        {
            e.paths.into_iter().for_each(&tell);
        }
    })
    .ok()?;
    w.watch(folder, RecursiveMode::Recursive).ok()?;
    Some(w)
}

fn open(file: &Path) {
    let tool = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(tool).arg(file).spawn();
}
