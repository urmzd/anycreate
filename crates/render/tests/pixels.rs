//! Reads pixels back from the GPU, so a wrong colour or place fails here.

use anycreate_core::{Film, LIB, run};
use anycreate_render::{Compositor, Gpu, Problem, export, sound};
use std::{
    path::Path,
    process::Command,
    sync::{LazyLock, Mutex},
};

/// One GPU device for all tests. The tests take turns.
static GPU: LazyLock<Mutex<Gpu>> = LazyLock::new(|| Mutex::new(Gpu::headless().expect("the tests need a GPU")));

struct Shot {
    bytes: Vec<u8>,
    width: usize,
    problems: Vec<Problem>,
}

impl Shot {
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 4;
        [self.bytes[i], self.bytes[i + 1], self.bytes[i + 2]]
    }
    #[track_caller]
    fn is(&self, x: usize, y: usize, want: [u8; 3]) {
        let got = self.at(x, y);
        assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 3), "pixel {x},{y} is {got:?}, not {want:?}");
    }
    /// How many pixels are not the same as in another picture.
    fn differs(&self, other: &Shot) -> usize {
        self.bytes.chunks(4).zip(other.bytes.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > 3)).count()
    }
}

fn film(source: &str, root: &Path) -> Film {
    run(source, &root.join("film.js")).unwrap_or_else(|e| panic!("{e}\n{source}")).film
}
fn shoot(source: &str, frame: i64) -> Shot {
    shoot_in(source, frame, Path::new("."), 1)
}
fn shoot_in(source: &str, frame: i64, root: &Path, part: u32) -> Shot {
    let gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let film = film(source, root);
    let mut c = Compositor::new(gpu.clone());
    c.set_root(root);
    let size = film.size.map(|v| v / part);
    let target = export::screen(&c, size);
    let problems = c.draw_to(&film, frame, &target);
    Shot { bytes: export::read(&c, &target).unwrap(), width: size[0] as usize, problems }
}
const SMALL: &str = "film({ size: [200, 100], fps: 10, duration: 2, background: '#000' });\n";
fn small(rest: &str, frame: i64) -> Shot {
    let shot = shoot(&format!("{SMALL}{rest}"), frame);
    assert_eq!(shot.problems, vec![], "{rest}");
    shot
}
fn ffmpeg(args: &[&str]) {
    let out = Command::new("ffmpeg").args(["-v", "error", "-y"]).args(args).output().expect("the tests need ffmpeg");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_solid_fills_the_frame_and_an_empty_film_shows_the_background() {
    small("solid('#4080c0');", 0).is(0, 0, [64, 128, 192]);
    small("solid('#4080c0');", 0).is(199, 99, [64, 128, 192]);
    shoot("film({ size: [200, 100], background: '#102030' });", 0).is(100, 50, [16, 32, 48]);
}

#[test]
fn later_layers_cover_earlier_ones_and_opacity_mixes_them() {
    small("solid('#ff0000'); solid('#0000ff');", 0).is(50, 50, [0, 0, 255]);
    small("solid('#ff0000'); solid({ color: '#0000ff', opacity: 0.5 });", 0).is(50, 50, [128, 0, 128]);
    small("solid('#ff0000'); solid({ color: '#0000ff', on: false });", 0).is(50, 50, [255, 0, 0]);
}

#[test]
fn a_layer_shows_only_in_its_span() {
    let at = |f| small("solid({ color: '#fff', at: 0.5, to: 1 });", f).at(10, 10)[0];
    assert_eq!([at(4), at(5), at(9), at(10)], [0, 255, 255, 0]);
}

#[test]
fn position_anchor_scale_and_rotation_place_a_box() {
    let s = small("rect({ size: [40, 20], position: [50, 50], color: '#fff' });", 0);
    s.is(31, 41, [255; 3]);
    s.is(69, 59, [255; 3]);
    s.is(28, 50, [0; 3]);
    s.is(72, 50, [0; 3]);
    let s = small("rect({ size: [40, 20], position: [50, 50], anchor: 0, scale: 2, color: '#fff' });", 0);
    s.is(128, 88, [255; 3]);
    s.is(48, 60, [0; 3]);
    let s = small("rect({ size: [80, 10], position: [100, 50], rotation: 90, color: '#fff' });", 0);
    s.is(100, 15, [255; 3]);
    s.is(130, 50, [0; 3]);
}

#[test]
fn shapes_have_corners_outlines_and_soft_masks() {
    let s = small("ellipse({ size: [80, 80], position: [100, 50], color: '#fff' });", 0);
    s.is(100, 50, [255; 3]);
    s.is(65, 15, [0; 3]);
    let s = small("ellipse({ size: [80, 80], position: [100, 50], color: '#fff', stroke: 6 });", 0);
    s.is(100, 50, [0; 3]);
    s.is(63, 50, [255; 3]);
    let s = small("rect({ size: [80, 80], position: [100, 50], radius: 30, color: '#fff' });", 0);
    s.is(62, 12, [0; 3]);
    s.is(100, 12, [255; 3]);
    let s = small("solid({ color: '#fff', mask: { shape: 'rect', position: [100, 50], size: [60, 60], feather: 10 } });", 0);
    s.is(100, 50, [255; 3]);
    s.is(10, 50, [0; 3]);
    assert!((90..=165).contains(&s.at(70, 50)[0]), "the edge is soft: {:?}", s.at(70, 50));
    small("solid({ color: '#fff', mask: { size: [60, 60], invert: true } });", 0).is(100, 50, [0; 3]);
}

#[test]
fn gradients_run_in_their_direction() {
    let s = small("gradient({ colors: ['#000', '#fff'], angle: 0 });", 0);
    assert!(s.at(3, 50)[0] < 10 && s.at(196, 50)[0] > 245);
    s.is(100, 50, [128; 3]);
    let s = small("gradient({ colors: ['#000', '#fff'] });", 0);
    assert!(s.at(100, 2)[0] < 10 && s.at(100, 97)[0] > 245);
}

#[test]
fn blends_follow_their_formula() {
    for (blend, want) in [("add", [192, 128, 255]), ("multiply", [32, 32, 0]), ("screen", [160, 160, 255]), ("normal", [64, 128, 255])] {
        small(&format!("solid('#808000'); solid({{ color: '#4080ff', blend: '{blend}' }});"), 0).is(
            50,
            50,
            if blend == "multiply" {
                [32, 64, 0]
            } else if blend == "screen" {
                [160, 192, 255]
            } else if blend == "add" {
                [192, 255, 255]
            } else {
                want
            },
        );
    }
}

#[test]
fn an_adjustment_changes_only_what_is_below_it() {
    let s = small("solid('#ff0000'); adjustment(grade({ saturation: 0 })); rect({ size: [20, 20], position: [20, 20], color: '#00ff00' });", 0);
    s.is(150, 50, [76; 3]);
    s.is(20, 20, [0, 255, 0]);
    let s = small("solid('#ff0000'); adjustment({ effects: [grade({ saturation: 0 })], mask: { shape: 'rect', position: [150, 50], size: [100, 100] } });", 0);
    s.is(150, 50, [76; 3]);
    s.is(40, 50, [255, 0, 0]);
    small("solid('#ff0000'); adjustment({ effects: [grade({ saturation: 0 })], opacity: 0 });", 0).is(150, 50, [255, 0, 0]);
}

#[test]
fn an_effect_on_a_layer_leaves_the_rest_alone() {
    let s = small("solid('#0000ff'); rect({ size: [40, 40], color: '#fff', effects: [blur(20)] });", 0);
    s.is(5, 5, [0, 0, 255]);
    assert!(s.at(75, 50)[0] > 20, "the blur leaves its box");
}

#[test]
fn every_effect_changes_a_picture_and_amount_zero_does_not() {
    let base = "gradient({ colors: ['#e02010', '#1040e0', '#f0f0a0'], angle: 20 }); rect({ size: [60, 40], position: [90, 40], color: '#f8f8f8', rotation: 12 }); rect({ size: [30, 30], position: [150, 70], color: '#00b140' });\n";
    let plain = small(base, 3);
    for (name, effect) in LIB.effects.iter() {
        let options = match name {
            "rush" => "strength: 0.4",
            "bars" => "ratio: 4",
            "grade" => "contrast: 1.6",
            "punch" => "size: 0.2",
            _ => "",
        };
        assert!(small(&format!("{base}adjustment({name}({{ {options} }}));"), 3).differs(&plain) > 200, "{name} changes nothing");
        assert_eq!(
            small(&format!("{base}adjustment({name}({{ {options}, amount: 0 }}));").replace("{ ,", "{"), 3).differs(&plain),
            0,
            "{name} is on at amount 0"
        );
        assert!(effect.options.0.len() < 15);
    }
}

#[test]
fn a_hit_is_off_between_its_frames() {
    let source = "gradient({ colors: ['#000', '#fff'], angle: 0 }); adjustment(punch({ at: 1, up: 0, down: 3, size: 0.5 }));";
    let plain = small("gradient({ colors: ['#000', '#fff'], angle: 0 });", 0);
    let moved = |f| small(source, f).differs(&plain) > 0;
    assert_eq!([moved(9), moved(10), moved(12), moved(13)], [false, true, true, false]);
}

#[test]
fn a_shader_from_the_script_draws_and_its_errors_name_the_line() {
    small("solid('#ff0000'); adjustment(shader(`fn effect(uv: vec2f) -> vec4f { return vec4f(0.0, P.green, 0.0, 1.0); }`, { green: 0.5 }));", 0).is(
        9,
        9,
        [0, 128, 0],
    );
    let s = shoot(&format!("{SMALL}\nsolid('#ff0000');\nadjustment(shader(`fn effect(uv: vec2f) -> vec4f {{\n  return nothing(uv);\n}}`));"), 0);
    assert_eq!(s.problems.len(), 1);
    assert_eq!(s.problems[0].line, Some(4));
    let message = &s.problems[0].message;
    assert!(message.contains("shader line 2") && message.contains("nothing"), "{message}");
    s.is(9, 9, [255, 0, 0]);
}

#[test]
fn text_draws_in_place_and_words_arrive_one_at_a_time() {
    let lit = |s: &Shot, from: usize, to: usize| (0..100).flat_map(|y| (from..to).map(move |x| (x, y))).filter(|(x, y)| s.at(*x, *y)[0] > 128).count();
    let s = small("text('HI HI', { size: 60, color: '#fff' });", 0);
    let (left, right) = (lit(&s, 0, 100), lit(&s, 100, 200));
    assert!(left > 300 && right > 300, "{left} and {right}");
    assert!(left.abs_diff(right) < left / 4, "the words are in the middle: {left} and {right}");
    let words = "text('HI HI', { size: 60, color: '#fff', reveal: 'words', stagger: 0.5, revealTime: 0.1 });";
    let (first, both) = (small(words, 3), small(words, 9));
    assert!(lit(&first, 0, 100) > 300 && lit(&first, 100, 200) == 0);
    assert!(lit(&both, 100, 200) > 300);
    let starts = small("text('HI HI', { size: 60, color: '#fff', starts: [0, 1.5], revealTime: 0.1 });", 10);
    assert_eq!(lit(&starts, 100, 200), 0);
}

#[test]
fn words_that_fade_in_never_move() {
    let words = "film({ size: [400, 200], fps: 30, duration: 1, background: '#000' });
        text('AVA TO', { size: 91, color: '#fff', starts: [0.2, 0.5], arrive: 'fade', revealTime: 0.1, position: [201.3, 97.7] });";
    let shots: Vec<Shot> = (0..30).map(|n| shoot(words, n)).collect();
    let light =
        |s: &Shot, from: usize, to: usize| -> Vec<f32> { (0..200).flat_map(|y| (from..to).map(move |x| (x, y))).map(|(x, y)| s.at(x, y)[0] as f32).collect() };
    let edge = (1..400).find(|x| (0..200).all(|y| shots[29].at(*x, y)[0] == 0) && (0..*x).any(|c| (0..200).any(|y| shots[29].at(c, y)[0] > 0))).unwrap();
    for (from, to, first) in [(0, edge, 6), (edge, 400, 15)] {
        let still = light(&shots[29], from, to);
        assert!(still.iter().sum::<f32>() > 1000.0);
        assert!(light(&shots[first - 1], from, to).iter().all(|v| *v == 0.0), "nothing shows before the word is said");
        // Each frame is the finished word with less light. A word that moved or grew would differ at its edges.
        for (n, part) in [(first, 1.0 / 3.0), (first + 1, 2.0 / 3.0), (first + 2, 1.0), (first + 9, 1.0)] {
            let far = light(&shots[n], from, to).iter().zip(&still).map(|(a, b)| (a - b * part).abs()).fold(0.0, f32::max);
            assert!(far <= 2.0, "frame {n} is off by {far}");
        }
    }
}

#[test]
fn a_missing_font_and_a_missing_file_are_problems_and_the_rest_still_draws() {
    let s = shoot(&format!("{SMALL}solid('#00ff00');\nvideo('none.mp4');\ntext('A', {{ font: 'No Such Font' }});"), 0);
    s.is(3, 3, [0, 255, 0]);
    assert_eq!(s.problems.iter().map(|p| p.line).collect::<Vec<_>>(), [Some(3), Some(4)]);
    assert!(s.problems[0].message.contains("There is no file"));
}

#[test]
fn a_group_moves_and_fades_as_one() {
    let s = small(
        "solid('#ff0000'); group({ position: [150, 50], opacity: 0.5 }, () => { rect({ size: [40, 40], color: '#fff' }); rect({ size: [40, 40], color: '#0000ff' }); });",
        0,
    );
    s.is(150, 50, [128, 0, 128]);
    s.is(100, 50, [255, 0, 0]);
}

#[test]
fn a_smaller_preview_shows_the_same_picture() {
    let source = "film({ size: [400, 200], fps: 10, duration: 1 }); solid('#203040'); rect({ size: [100, 100], position: [100, 100], color: '#fff' }); adjustment(vignette(0.5));";
    let (full, half) = (shoot(source, 0), shoot_in(source, 0, Path::new("."), 2));
    for (x, y) in [(50, 50), (20, 20), (150, 50), (190, 95)] {
        half.is(x, y, full.at(x * 2, y * 2));
    }
}

/// A clip in which the brightness of a frame tells its number.
fn clip(folder: &Path) {
    ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "color=black:s=64x64:r=30:d=2,format=gray,geq=lum='16+N*3'",
        "-c:v",
        "libx264",
        "-qp",
        "0",
        "-pix_fmt",
        "yuv420p",
        "-color_range",
        "tv",
        folder.join("steps.mp4").to_str().unwrap(),
    ]);
}
fn step(n: i64) -> u8 {
    (16 + n * 3) as u8
}

#[test]
fn a_clip_shows_the_right_frame_in_any_order_and_at_any_speed() {
    let dir = tempfile::tempdir().unwrap();
    clip(dir.path());
    let head = "film({ size: [64, 64], fps: 30, duration: 2 }); ";
    let gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let show = |options: &str, frames: &[i64]| -> Vec<u8> {
        let film = film(&format!("{head}video('steps.mp4', {{ {options} }});"), dir.path());
        let mut c = Compositor::new(gpu.clone());
        c.set_root(dir.path());
        let target = export::screen(&c, film.size);
        frames
            .iter()
            .map(|f| {
                assert_eq!(c.draw_to(&film, *f, &target), vec![]);
                export::read(&c, &target).unwrap()[4 * (32 * 64 + 32)]
            })
            .collect()
    };
    let near = |got: Vec<u8>, want: &[i64]| {
        assert!(got.iter().zip(want).all(|(g, w)| g.abs_diff(step(*w)) <= 1), "{got:?} is not {:?}", want.iter().map(|w| step(*w)).collect::<Vec<_>>())
    };
    near(show("", &[0, 1, 2, 30, 59, 5, 31]), &[0, 1, 2, 30, 59, 5, 31]);
    near(show("speed: 0.5", &[0, 1, 2, 3, 40]), &[0, 0, 1, 1, 20]);
    near(show("start: 1, speed: 1", &[0, 10]), &[30, 40]);
    near(show("start: 1.5", &[50]), &[59]); // after its end, a clip holds its last frame
    near(show("time: ramp({ hit: 1, frame: 0.5, speeds: [1, 0.2, 1] })", &[30]), &[15]);
}

#[test]
fn numbered_pictures_show_the_right_one_from_any_start() {
    let dir = tempfile::tempdir().unwrap();
    // The row starts at 38, and picture n has the brightness n * 2.
    for i in 38..128u8 {
        image::RgbImage::from_pixel(16, 16, image::Rgb([i * 2; 3])).save(dir.path().join(format!("p{i:04}.png"))).unwrap();
    }
    for start in [0, 1, 7, 12, 29, 44, 45, 59, 60, 89] {
        let s = shoot_in(
            &format!("film({{ size: [16, 16], fps: 30, duration: 1 }}); video('p%04d.png', {{ rate: 30, time: ({start} + 0.5) / 30 }});"),
            0,
            dir.path(),
            1,
        );
        assert_eq!(s.problems, vec![], "picture {start}");
        let want = (38 + start) * 2;
        assert!((s.at(8, 8)[0] as i32 - want).abs() <= 1, "picture {start} shows {} and not {want}", s.at(8, 8)[0]);
    }
    let none = shoot_in("film({ size: [16, 16] }); video('q%04d.png', { rate: 30 });", 0, dir.path(), 1);
    assert!(none.problems[0].message.contains("There are no pictures like"), "{}", none.problems[0].message);
}

#[test]
fn a_clip_with_clear_parts_mixes_with_the_picture_below() {
    let dir = tempfile::tempdir().unwrap();
    for i in 0..3 {
        image::RgbaImage::from_fn(64, 64, |x, _| image::Rgba([255, 0, 0, if x < 32 { 128 } else { 0 }])).save(dir.path().join(format!("{i:03}.png"))).unwrap();
    }
    let s = shoot_in("film({ size: [64, 64], fps: 30, duration: 1 }); solid('#0000ff'); video('%03d.png', { rate: 30 });", 1, dir.path(), 1);
    assert_eq!(s.problems, vec![]);
    s.is(10, 32, [128, 0, 127]);
    s.is(50, 32, [0, 0, 255]);
}

#[test]
fn an_export_has_every_frame_the_right_colours_and_the_right_loudness() {
    let dir = tempfile::tempdir().unwrap();
    ffmpeg(&["-f", "lavfi", "-i", "sine=frequency=330:duration=3,volume=0.2", dir.path().join("tone.wav").to_str().unwrap()]);
    let film = film(
        "film({ size: [320, 180], fps: 30, duration: 2.5 }); solid('#c04020'); rect({ size: [80, 80], position: [240, 90], color: keys([0, '#2040c0'], [2.5, '#20c040']) }); audio('tone.wav', { at: 0.5 });",
        dir.path(),
    );
    let out = dir.path().join("made/out.mp4");
    let gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    let mut c = Compositor::new(gpu.clone());
    c.set_root(dir.path());
    let mut last = 0.0;
    let report = export::export(&mut c, &film, dir.path(), &out, |k| {
        assert!(k >= last);
        last = k;
        true
    })
    .unwrap()
    .unwrap();
    assert_eq!(last, 1.0);
    assert_eq!((report.frames, report.fps, report.size), (75, 30.0, [320, 180]));
    assert_eq!(report.warnings, Vec::<String>::new());
    assert!((report.loudness.unwrap() + 14.0).abs() <= 1.0);
    ffmpeg(&["-i", out.to_str().unwrap(), "-frames:v", "1", dir.path().join("first.png").to_str().unwrap()]);
    let first = image::open(dir.path().join("first.png")).unwrap().to_rgb8();
    for ((x, y), want) in [((40, 90), [192u8, 64, 32]), ((240, 90), [32, 64, 192])] {
        let got = first.get_pixel(x, y).0;
        assert!(got.iter().zip(want).all(|(a, b)| a.abs_diff(b) <= 8), "{got:?} is not {want:?}");
    }
    let quiet = sound::mix(&film, dir.path()).unwrap().unwrap();
    assert_eq!(quiet.samples.len(), (2.5 * 48000.0) as usize * 2);
    let start = quiet.samples.iter().position(|v| v.abs() > 0.001).unwrap() / 2;
    assert!(start.abs_diff(24_000) < 100, "the sound starts at half a second, not at sample {start}");
    assert!(sound::peaks(&quiet.samples, 10)[5] > 0.015); // one channel spreads over two at -3 dB

    let stopped = dir.path().join("stopped.mp4");
    assert!(export::export(&mut c, &film, dir.path(), &stopped, |k| k < 0.3).unwrap().is_none());
    assert!(!stopped.exists(), "a stopped export leaves no file");
}

#[test]
fn the_first_film_and_the_examples_draw_without_problems() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gpu = GPU.lock().unwrap_or_else(|e| e.into_inner());
    for name in ["templates/film.js", "examples/title/film.js"] {
        let film = anycreate_core::load(&top.join(name), std::rc::Rc::new(sound::Listener)).unwrap_or_else(|e| panic!("{name}: {e}")).film;
        let mut c = Compositor::new(gpu.clone());
        let target = export::screen(&c, film.size.map(|v| v / 4 * 2));
        for part in 0..6 {
            assert_eq!(c.draw_to(&film, film.frames() * part / 6, &target), vec![], "{name}");
        }
    }
}
