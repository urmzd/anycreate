//! The work behind the window: one thread runs scripts, one draws, so typing never waits.

use anycreate_core::{Film, ScriptError};
use anycreate_render::{Compositor, Gpu, Picture, Problem, export, sound};
use eframe::{egui, egui_wgpu::RenderState, wgpu};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
};

pub enum Event {
    /// The script made a film. `files` are the other files it read.
    Film {
        film: Arc<Film>,
        files: Vec<PathBuf>,
    },
    Failed(ScriptError),
    Sound(Result<Option<Arc<sound::Sound>>, String>),
    Frame {
        id: egui::TextureId,
        size: [u32; 2],
        /// Which order this picture answers.
        order: u64,
        problems: Vec<Problem>,
    },
    Exporting(f32),
    Exported(Result<Option<export::Report>, String>),
}

enum Draw {
    Frame { film: Arc<Film>, frame: i64, size: [u32; 2], order: u64 },
    Forget,
}

pub struct Engine {
    script: Sender<String>,
    draw: Sender<Draw>,
    send: Sender<Event>,
    pub events: Receiver<Event>,
    ctx: egui::Context,
    root: PathBuf,
    /// How many pictures the window has asked for.
    pub orders: u64,
}

impl Engine {
    pub fn new(ctx: &egui::Context, state: &RenderState, path: &Path) -> Self {
        let (send, events) = channel();
        let root = folder(path);
        let (script, scripts) = channel::<String>();
        {
            let (mix, mixes) = channel::<Arc<Film>>();
            {
                let (root, send, ctx) = (root.clone(), send.clone(), ctx.clone());
                std::thread::spawn(move || run_mixes(&root, &mixes, &send, &ctx));
            }
            let (path, send, ctx) = (path.to_path_buf(), send.clone(), ctx.clone());
            std::thread::spawn(move || run_scripts(&path, &mix, &scripts, &send, &ctx));
        }
        let (draw, draws) = channel::<Draw>();
        {
            let (state, root, send, ctx) = (state.clone(), root.clone(), send.clone(), ctx.clone());
            std::thread::spawn(move || run_draws(&state, &root, &draws, &send, &ctx));
        }
        Self { script, draw, send, events, ctx: ctx.clone(), root, orders: 0 }
    }

    pub fn run(&self, text: &str) {
        let _ = self.script.send(text.to_string());
    }

    /// Asks for a picture. A newer order takes the place of one that still waits.
    pub fn show(&mut self, film: &Arc<Film>, frame: i64, size: [u32; 2]) {
        self.orders += 1;
        let _ = self.draw.send(Draw::Frame { film: film.clone(), frame, size, order: self.orders });
    }

    /// A clip or a picture changed on disk.
    pub fn forget(&self) {
        let _ = self.draw.send(Draw::Forget);
    }

    /// Exports on its own GPU device, so the preview stays free. Set `stop` to end it.
    pub fn export(&self, film: Arc<Film>, out: PathBuf, stop: Arc<AtomicBool>) {
        let (send, ctx, root) = (self.send.clone(), self.ctx.clone(), self.root.clone());
        std::thread::spawn(move || {
            let made = Gpu::headless().and_then(|gpu| {
                let mut renderer = Compositor::new(gpu);
                renderer.set_root(&root);
                let mut last = -1.0;
                export::export(&mut renderer, &film, &root, &out, |part| {
                    if part - last >= 0.01 {
                        last = part;
                        let _ = send.send(Event::Exporting(part));
                        ctx.request_repaint();
                    }
                    !stop.load(Relaxed)
                })
            });
            let _ = send.send(Event::Exported(made.map_err(|e| format!("{e:#}"))));
            ctx.request_repaint();
        });
    }
}

pub fn folder(path: &Path) -> PathBuf {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf()
}

/// Waits for the next message, then skips to the newest one.
fn newest<T>(from: &Receiver<T>) -> Option<T> {
    let mut last = from.recv().ok()?;
    while let Ok(next) = from.try_recv() {
        last = next;
    }
    Some(last)
}

fn run_scripts(path: &Path, mixes: &Sender<Arc<Film>>, scripts: &Receiver<String>, send: &Sender<Event>, ctx: &egui::Context) {
    while let Some(text) = newest(scripts) {
        let event = match anycreate_core::run_with(&text, path, Rc::new(sound::Listener)) {
            Err(e) => Event::Failed(e),
            Ok(made) => {
                let film = Arc::new(made.film);
                let _ = mixes.send(film.clone());
                Event::Film { film, files: made.files }
            }
        };
        if send.send(event).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Mixes the sound again when a sound changed. Mixing never holds up the picture.
fn run_mixes(root: &Path, mixes: &Receiver<Arc<Film>>, send: &Sender<Event>, ctx: &egui::Context) {
    let mut last = None;
    while let Some(film) = newest(mixes) {
        // A file that changed on disk needs a new mix too.
        let files: Vec<_> = film.audio.iter().map(|a| std::fs::metadata(root.join(&a.source)).and_then(|m| m.modified()).ok()).collect();
        let now = Some((film.audio.clone(), film.duration.to_bits(), files));
        if last == now {
            continue;
        }
        last = now;
        let mixed = sound::mix(&film, root).map(|s| s.map(Arc::new)).map_err(|e| format!("{e:#}"));
        if send.send(Event::Sound(mixed)).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

fn run_draws(state: &RenderState, root: &Path, draws: &Receiver<Draw>, send: &Sender<Event>, ctx: &egui::Context) {
    let mut renderer = Compositor::new(Gpu { device: state.device.clone(), queue: state.queue.clone() });
    renderer.set_root(root);
    // Three pictures in turn: one on the screen, one on its way, one to draw into.
    let mut pictures: Vec<(Picture, egui::TextureId)> = vec![];
    let mut turn = 0;
    while let Ok(first) = draws.recv() {
        let mut next = None;
        for d in std::iter::once(first).chain(draws.try_iter()) {
            match d {
                Draw::Forget => renderer.media.forget(),
                d => next = Some(d),
            }
        }
        let Some(Draw::Frame { film, frame, size, order }) = next else { continue };
        if pictures.first().is_none_or(|(p, _)| p.size != size) {
            let mut screen = state.renderer.write();
            for i in 0..3 {
                let picture = export::screen(&renderer, size);
                if let Some((old, id)) = pictures.get_mut(i) {
                    screen.update_egui_texture_from_wgpu_texture(&state.device, &picture.view, wgpu::FilterMode::Linear, *id);
                    *old = picture;
                } else {
                    let id = screen.register_native_texture(&state.device, &picture.view, wgpu::FilterMode::Linear);
                    pictures.push((picture, id));
                }
            }
        }
        turn = (turn + 1) % pictures.len();
        let (picture, id) = &pictures[turn];
        let problems = renderer.draw_to(&film, frame, picture);
        if send.send(Event::Frame { id: *id, size, order, problems }).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}
