//! The timeline. It reads the film and never changes it: the script is the only source.

use crate::theme;
use eframe::egui::{self, Align2, Color32, CornerRadius, Rect, Response, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use native_editor_core::{Film, Kind, Layer};

const NAMES: f32 = 190.0;
const RULER: f32 = 26.0;
const MARKERS: f32 = 20.0;
const WAVE: f32 = 40.0;
const ROW: f32 = 26.0;
const SOUND: f32 = 34.0;

/// The part of the film that the timeline shows, in seconds.
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub from: f64,
    pub length: f64,
}

/// What a person did.
#[derive(Debug, Default)]
pub struct Did {
    /// Go to this film second.
    pub seek: Option<f64>,
    /// Go to this line of the script, in this file when it is not the film.
    pub line: Option<(u32, Option<String>)>,
}

/// One sound of the film, ready to draw.
pub struct Wave {
    pub name: String,
    pub line: Option<u32>,
    pub file: Option<String>,
    pub at: f64,
    pub to: f64,
    /// 0 to 1, from `at` to `to`.
    pub peaks: Vec<f32>,
}

pub struct Input<'a> {
    pub film: &'a Film,
    pub now: f64,
    pub peaks: &'a [f32],
    /// Every sound on its own, in the order of the script.
    pub sounds: &'a [Wave],
    /// The line of the script that the cursor is on.
    pub line: u32,
}

/// Layers as the eye sees them: the top layer first, the layers of a group under it.
fn rows<'a>(layers: &'a [Layer], depth: usize, out: &mut Vec<(usize, &'a Layer)>) {
    for layer in layers.iter().rev() {
        out.push((depth, layer));
        // A part of a pack is one thing here. Its layers belong to the pack.
        if let Kind::Group { layers } = &layer.kind
            && layer.part.is_none()
        {
            rows(layers, depth + 1, out);
        }
    }
}

pub fn clock(seconds: f64, digits: usize) -> String {
    let unit = 10f64.powi(digits as i32);
    let all = (seconds.max(0.0) * unit + 1e-6).floor() / unit;
    let minutes = (all / 60.0).floor();
    let width = if digits == 0 { 2 } else { 3 + digits };
    format!("{minutes:.0}:{:0width$.digits$}", all - minutes * 60.0)
}

pub fn show(ui: &mut Ui, view: &mut View, input: &Input) -> Did {
    let film = input.film;
    let mut did = Did::default();
    let mut list = vec![];
    rows(&film.layers, 0, &mut list);
    // The layer that the cursor is in: the last one that starts on or before its line.
    let own = list.iter().filter(|(_, l)| l.file.is_none()).filter_map(|(_, l)| l.line);
    let chosen = own.chain(input.sounds.iter().filter(|s| s.file.is_none()).filter_map(|s| s.line)).filter(|l| *l <= input.line).max();

    let all = ui.available_rect_before_wrap();
    let left = all.left() + theme::EDGE as f32;
    let track = Rect::from_min_max(pos2(left + NAMES, all.top()), pos2(all.right() - theme::EDGE as f32, all.bottom()));
    zoom(ui, view, film.duration, track, all);
    let x = |t: f64| track.left() + ((t - view.from) / view.length) as f32 * track.width();
    let time = |x: f32| view.from + ((x - track.left()) / track.width()) as f64 * view.length;

    // ---------- Ruler, markers and sound: they stay while the layers scroll ----------
    let markers = if film.markers.is_empty() { 0.0 } else { MARKERS };
    let wave = if input.peaks.is_empty() { 0.0 } else { WAVE };
    let head = Rect::from_min_size(all.min, vec2(all.width(), RULER + markers + wave));
    let scrub =
        ui.interact(Rect::from_x_y_ranges(track.x_range(), head.y_range()).expand2(vec2(8.0, 0.0)), ui.scope_id().with("scrub"), Sense::click_and_drag());
    let scrub = scrub.on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
    if let Some(p) = scrub.interact_pointer_pos().filter(|_| scrub.is_pointer_button_down_on() || scrub.clicked()) {
        did.seek = Some(time(p.x).clamp(0.0, film.duration));
    }
    let paint = ui.painter_at(all);
    let ruler = Rect::from_min_size(pos2(track.left(), head.top()), vec2(track.width(), RULER));
    let step = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0]
        .into_iter()
        .find(|s| s / view.length * track.width() as f64 >= 64.0)
        .unwrap_or(600.0);
    let inside = paint.with_clip_rect(track.expand2(vec2(1.0, 0.0)));
    for grid in &film.beats {
        if grid.length / view.length * (track.width() as f64) < 7.0 {
            continue;
        }
        let first = ((view.from.max(grid.from.unwrap_or(0.0)) - grid.offset) / grid.length).ceil();
        let mut t = grid.offset + first * grid.length;
        while t <= (view.from + view.length).min(grid.to.unwrap_or(film.duration)) {
            inside.vline(x(t), ruler.bottom() - 5.0..=ruler.bottom(), Stroke::new(1.0, theme::QUIET));
            t += grid.length;
        }
    }
    let digits = usize::from(step < 1.0);
    let label = paint.layout_no_wrap(clock(0.0, digits), theme::mono(11.5), theme::QUIET).size().x;
    let mut t = (view.from / step).ceil() * step;
    while t <= view.from + view.length + 1e-6 {
        if t <= film.duration + 1e-6 {
            inside.vline(x(t), ruler.bottom()..=all.bottom(), Stroke::new(1.0, theme::CARD));
            // The playhead must not cover a time, and the last time must not cover the one before it.
            if x(t) + 6.0 + label <= track.right() {
                inside.text(pos2(x(t) + 6.0, ruler.center().y - 2.0), Align2::LEFT_CENTER, clock(t, digits), theme::mono(11.5), theme::QUIET);
            }
        }
        t += step;
    }
    let mut free = f32::MIN;
    for m in &film.markers {
        let (mx, y) = (x(m.at), ruler.bottom());
        inside.add(egui::Shape::convex_polygon(vec![pos2(mx - 4.0, y + 3.0), pos2(mx + 4.0, y + 3.0), pos2(mx, y + 10.0)], theme::MUTED, Stroke::NONE));
        if mx + 8.0 > free {
            let end = inside.text(pos2(mx + 8.0, y + MARKERS / 2.0 - 1.0), Align2::LEFT_CENTER, &m.name, theme::sans(12.0), theme::MUTED);
            free = end.right();
        }
    }
    if wave > 0.0 {
        let r = Rect::from_min_size(pos2(track.left(), ruler.bottom() + markers), vec2(track.width(), WAVE));
        paint.text(pos2(left, r.center().y), Align2::LEFT_CENTER, "Sound", theme::sans(13.0), theme::MUTED);
        wave_line(&inside, r, input.peaks, |px| time(px) / film.duration, theme::QUIET);
    }
    paint.hline(all.x_range(), head.bottom(), Stroke::new(1.0, theme::LINE));

    // ---------- Layers ----------
    let body = Rect::from_min_max(pos2(all.left(), head.bottom() + 1.0), all.max);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(body));
    egui::ScrollArea::vertical().auto_shrink(false).show(&mut inner, |ui| {
        ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
        ui.add_space(4.0);
        for (depth, layer) in &list {
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
            let response = named(response, layer);
            let on = chosen.is_some() && layer.line == chosen;
            let p = ui.painter();
            if on || response.hovered() {
                p.rect_filled(
                    rect.shrink2(vec2(6.0, 1.0)),
                    CornerRadius::same(theme::RADIUS),
                    if on { theme::ACCENT.gamma_multiply(0.16) } else { theme::CARD },
                );
            }
            let ink = if !layer.on { theme::QUIET } else { theme::TEXT };
            row_name(p, &layer.name, ink, left + *depth as f32 * 14.0, track.left(), rect, ui.clip_rect());
            let bars = p.with_clip_rect(track.intersect(ui.clip_rect()));
            let bar = Rect::from_min_max(
                pos2(x(layer.at.max(0.0)), rect.top() + 3.0),
                pos2(x(layer.to.min(film.duration)).max(x(layer.at.max(0.0)) + 3.0), rect.bottom() - 3.0),
            );
            let fill = theme::fill(&layer.kind);
            bars.rect_filled(bar, CornerRadius::same(4), if layer.on { fill } else { fill.gamma_multiply(0.35) });
            if on {
                bars.rect_stroke(bar, CornerRadius::same(4), Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
            }
            for t in layer.key_times() {
                diamond(&bars, pos2(inside_bar(x(t), bar), bar.center().y), Color32::from_white_alpha(205));
            }
            if response.clicked() {
                did.line = layer.line.map(|l| (l, layer.file.clone()));
                if input.now < layer.at || input.now >= layer.to {
                    did.seek = Some(layer.at);
                }
            }
        }
        // ---------- Sounds, under the picture ----------
        for sound in input.sounds {
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), SOUND), Sense::click());
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Sound {}", sound.name)));
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let on = chosen.is_some() && sound.line == chosen;
            let p = ui.painter();
            if on || response.hovered() {
                p.rect_filled(
                    rect.shrink2(vec2(6.0, 1.0)),
                    CornerRadius::same(theme::RADIUS),
                    if on { theme::ACCENT.gamma_multiply(0.16) } else { theme::CARD },
                );
            }
            row_name(p, &sound.name, theme::TEXT, left, track.left(), rect, ui.clip_rect());
            let bars = p.with_clip_rect(track.intersect(ui.clip_rect()));
            let bar = Rect::from_min_max(pos2(x(sound.at), rect.top() + 3.0), pos2(x(sound.to).max(x(sound.at) + 3.0), rect.bottom() - 3.0));
            bars.rect_filled(bar, CornerRadius::same(4), theme::SOUND);
            wave_line(
                &bars,
                Rect::from_x_y_ranges(bar.x_range().intersection(track.x_range()), bar.y_range()),
                &sound.peaks,
                |px| (time(px) - sound.at) / (sound.to - sound.at),
                theme::SOUND_LINE,
            );
            if on {
                bars.rect_stroke(bar, CornerRadius::same(4), Stroke::new(1.5, theme::ACCENT), StrokeKind::Inside);
            }
            if response.clicked() {
                did.line = sound.line.map(|l| (l, sound.file.clone()));
                if input.now < sound.at || input.now >= sound.to {
                    did.seek = Some(sound.at);
                }
            }
        }
        ui.add_space(6.0);
    });

    // ---------- The playhead, over everything ----------
    let px = x(input.now).round();
    if track.expand(1.0).x_range().contains(px) {
        paint.vline(px, ruler.top() + 6.0..=all.bottom(), Stroke::new(1.5, theme::ACCENT));
        paint.rect_filled(Rect::from_center_size(pos2(px, ruler.top() + 7.0), vec2(9.0, 9.0)), CornerRadius::same(3), theme::ACCENT);
    }
    did
}

fn row_name(p: &egui::Painter, name: &str, ink: Color32, start: f32, end: f32, row: Rect, clip: Rect) {
    let end = end - 12.0;
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_string(), theme::sans(13.0), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(end - start);
    let galley = p.layout_job(job);
    p.with_clip_rect(Rect::from_min_max(row.min, pos2(end, row.bottom())).intersect(clip)).galley(
        pos2(start, row.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
}

/// Draws a waveform. `part` gives the place in the sound, 0 to 1, at a point on the screen.
fn wave_line(p: &egui::Painter, r: Rect, peaks: &[f32], part: impl Fn(f32) -> f64, color: Color32) {
    let count = peaks.len() as f64;
    let (half, mut px) = (r.height() / 2.0 - 3.0, r.left());
    while px < r.right() {
        let (a, b) = (part(px) * count, part(px + 2.0) * count);
        if a >= 0.0 && a < count {
            let peak = peaks[a as usize..(b.ceil() as usize).clamp(a as usize + 1, peaks.len())].iter().fold(0.0f32, |m, v| m.max(*v)).min(1.0);
            p.vline(px, r.center().y - peak * half - 0.5..=r.center().y + peak * half + 0.5, Stroke::new(1.4, color));
        }
        px += 2.0;
    }
}

/// The row has a name for tests and for screen readers.
fn named(response: Response, layer: &Layer) -> Response {
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Layer {}", layer.name)));
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A key at the edge of a bar moves inside it. In a bar of a few pixels, it sits in the middle.
fn inside_bar(x: f32, bar: Rect) -> f32 {
    if bar.width() > 8.0 { x.clamp(bar.left() + 4.0, bar.right() - 4.0) } else { bar.center().x }
}

fn diamond(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let r = 3.5;
    p.add(egui::Shape::convex_polygon(vec![pos2(c.x, c.y - r), pos2(c.x + r, c.y), pos2(c.x, c.y + r), pos2(c.x - r, c.y)], color, Stroke::NONE));
}

/// Pinch, or scroll with Command, to zoom around the pointer. Scroll sideways to move.
fn zoom(ui: &Ui, view: &mut View, duration: f64, track: Rect, all: Rect) {
    if view.length <= 0.0 || view.length > duration {
        *view = View { from: 0.0, length: duration };
    }
    let Some(pointer) = ui.input(|i| i.pointer.hover_pos()).filter(|p| all.contains(*p)) else {
        view.from = view.from.clamp(0.0, (duration - view.length).max(0.0));
        return;
    };
    let (pinch, side) = ui.input(|i| (i.zoom_delta() as f64, i.smooth_scroll_delta().x as f64));
    if pinch != 1.0 {
        let part = ((pointer.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
        let hold = view.from + part * view.length;
        view.length = (view.length / pinch).clamp(0.25f64.min(duration), duration);
        view.from = hold - part * view.length;
    }
    view.from = (view.from - side / track.width() as f64 * view.length).clamp(0.0, (duration - view.length).max(0.0));
}

/// Moves the view so the playhead stays inside it.
pub fn follow(view: &mut View, now: f64, duration: f64) {
    if now < view.from || now > view.from + view.length * 0.96 {
        view.from = (now - view.length * 0.1).clamp(0.0, (duration - view.length).max(0.0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clock_reads_like_a_clock() {
        assert_eq!(clock(0.0, 2), "0:00.00");
        assert_eq!(clock(61.239, 2), "1:01.23");
        assert_eq!(clock(59.999, 0), "0:59");
        assert_eq!(clock(125.0, 0), "2:05");
        assert_eq!(clock(1.5, 1), "0:01.5");
    }

    #[test]
    fn the_top_layer_comes_first() {
        let film = native_editor_core::run(
            "solid({ name: 'a' }); group({ name: 'g' }, () => { solid({ name: 'b' }); solid({ name: 'c' }); }); solid({ name: 'd' });",
            std::path::Path::new("film.js"),
        )
        .unwrap()
        .film;
        let mut list = vec![];
        rows(&film.layers, 0, &mut list);
        assert_eq!(list.iter().map(|(d, l)| format!("{d}{}", l.name)).collect::<Vec<_>>(), ["0d", "0g", "1c", "1b", "0a"]);
    }

    #[test]
    fn the_view_follows_the_playhead() {
        let mut v = View { from: 0.0, length: 2.0 };
        follow(&mut v, 5.0, 10.0);
        assert!(v.from <= 5.0 && v.from + v.length >= 5.0);
        follow(&mut v, 9.99, 10.0);
        assert_eq!(v.from, 8.0);
    }
}
