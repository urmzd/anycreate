//! What a person who writes a film can rely on.

use native_editor_core::{Ears, Film, Kind, LIB, Layer, ScriptError, run, run_with};
use std::{path::Path, rc::Rc, sync::Arc};

fn film(source: &str) -> Film {
    run(source, Path::new("film.js")).unwrap_or_else(|e| panic!("{e}\n{source}")).film
}
fn error(source: &str) -> ScriptError {
    run(source, Path::new("film.js")).expect_err("the script must fail")
}
fn only(source: &str) -> Layer {
    film(source).layers.remove(0)
}
#[track_caller]
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-3, "{a} is not {b}");
}

#[test]
fn every_snippet_of_the_library_runs() {
    for (name, entry) in LIB.layers.iter() {
        let made = film(&entry.snippet);
        assert_eq!(made.layers[0].kind.name(), name);
    }
    film(&LIB.film.snippet);
    for (name, effect) in LIB.effects.iter() {
        let layer = only(&format!("film({{ duration: 3 }}); adjustment({});", effect.snippet));
        assert_eq!(layer.effects[0].kind, name);
        assert_eq!(layer.effects[0].params.len(), effect.options.0.len() + 1, "{name} passes every option to the renderer");
    }
    for (name, _) in LIB.looks.iter() {
        assert_eq!(only(&format!("film({{ duration: 1 }}); adjustment(look('{name}'));")).effects.len(), 2);
    }
    for (name, tool) in LIB.tools.iter() {
        let code = match name {
            "keys" | "curve" => format!("solid({{ opacity: {} }});", tool.snippet),
            "ramp" => format!("video('a.mp4', {{ {} }});", tool.snippet),
            "slide" => format!("solid({{ {} }});", tool.snippet),
            "shader" => format!("adjustment([{}]);", tool.snippet),
            _ => tool.snippet.clone(),
        };
        film(&format!("film({{ duration: 3 }});\n{code}"));
    }
}

#[test]
fn defaults_fill_what_the_script_leaves_out() {
    let f = film("solid();");
    assert_eq!((f.size, f.fps, f.duration), ([1080, 1920], 30.0, 10.0));
    let l = &f.layers[0];
    assert_eq!((l.name.as_str(), l.at, l.to, l.line), ("Solid", 0.0, 10.0, Some(1)));
    assert_eq!(l.position.at::<2>(0), [540.0, 960.0]);
    assert_eq!(l.opacity.number(99), 1.0);
}

#[test]
fn the_film_ends_with_its_last_layer() {
    assert_eq!(film("solid({ at: 1, for: 2 }); text('a', { to: 2.5 });").duration, 3.0);
}

#[test]
fn a_function_gives_one_value_for_each_frame() {
    let l = only("film({ fps: 10, duration: 2 }); solid({ at: 0.5, to: 1.5, rotation: (t, l) => l.local * 100 });");
    assert_eq!((l.rotation.from, l.rotation.values.len()), (5, 10));
    near(l.rotation.number(7), 20.0);
    near(l.rotation.number(0), 0.0);
    near(l.rotation.number(99), 90.0);
}

#[test]
fn keys_ease_and_mark_their_times() {
    let l = only("film({ fps: 10, duration: 2 }); solid({ scale: keys([0, 1], [1, 3, 'linear'], [2, 3]) });");
    near(l.scale.at::<2>(5)[0], 2.0);
    assert_eq!(l.key_times(), vec![0.0, 1.0, 2.0]);
}

#[test]
fn colours_blend_between_keys() {
    let l = only("film({ fps: 10, duration: 1 }); solid({ color: keys([0, '#000'], [1, '#ffffff', 'linear']) });");
    let Kind::Solid { color, .. } = l.kind else { panic!() };
    near(color.at::<4>(5)[1], 0.5);
}

#[test]
fn a_curve_never_goes_past_its_keys() {
    let l = only("film({ fps: 60, duration: 3 }); video('a.mp4', { time: curve([0, 0], [1, 0.2], [1.2, 1], [3, 1.1]) });");
    let Kind::Video { time, .. } = l.kind else { panic!() };
    assert!(time.values.windows(2).all(|p| p[1] >= p[0] - 1e-5), "the clip runs backwards");
    assert!(time.max() <= 1.1 + 1e-4);
    near(time.number(60), 0.2);
    near(time.number(72), 1.0);
}

#[test]
fn a_ramp_keeps_the_frame_of_the_hit_on_the_hit() {
    let l = only("film({ fps: 30, duration: 4 }); video('a.mp4', { at: 1, to: 4, time: ramp({ hit: 2, frame: 1.5, speeds: [1, 0.2, 1] }) });");
    let Kind::Video { time, .. } = l.kind else { panic!() };
    near(time.number(60), 1.5);
    // Speed falls from 1 to 0.2 in one second, so the clip starts 0.6 s before the hit.
    near(time.number(30), 0.9);
    let near_hit = time.number(61) - time.number(60);
    assert!((near_hit * 30.0 - 0.2).abs() < 0.03, "slow on the hit: {near_hit}");
}

#[test]
fn a_changing_speed_adds_up() {
    let l = only("film({ fps: 30, duration: 4 }); video('a.mp4', { start: 1, speed: keys([0, 1], [2, 0, 'linear']) });");
    let Kind::Video { time, .. } = l.kind else { panic!() };
    near(time.number(0), 1.0);
    near(time.number(60), 2.0);
    near(time.number(90), 2.0);
}

#[test]
fn a_hit_rises_and_dies_away() {
    let l = only("film({ fps: 30, duration: 2 }); adjustment(punch({ at: 1, up: 2, down: 4 }));");
    let amount = l.effects[0].param("amount").unwrap();
    let on = |f| amount.number(f);
    near(on(27), 0.0);
    near(on(29), 0.5);
    near(on(30), 1.0);
    near(on(32), 0.25);
    near(on(34), 0.0);
    assert_eq!(l.effects[0].at, vec![1.0]);
}

#[test]
fn a_sum_can_pass_a_limit_by_a_hair() {
    assert_eq!(only("solid({ opacity: 0.1 + 0.2 + 0.7 + 1e-9 });").opacity.number(0), 1.0);
    assert_eq!(only("adjustment(grade({ warmth: 1.00000001 }));").effects[0].param("warmth").unwrap().number(0), 1.0);
}

#[test]
fn beats_give_seconds_and_a_grid() {
    let f = film("const beat = beats({ bpm: 120, offset: 0.08 }); film({ duration: 8 }); solid({ at: beat(2), to: beat(4) }); marker(beat.near(3), 'Near');");
    near(f.layers[0].at as f32, 1.08);
    assert_eq!(f.beats[0].length, 0.5);
    near(f.markers[0].at as f32, 3.08);
}

#[test]
fn a_slide_moves_the_layer_and_smears_it() {
    let l = only("film({ fps: 30, duration: 2 }); solid({ enter: slide('right', 0.5) });");
    assert_eq!(l.position.at::<2>(0), [540.0 + 1080.0, 960.0]);
    assert_eq!(l.position.at::<2>(20), [540.0, 960.0]);
    let smear = l.effects[0].param("distance").unwrap();
    assert!(smear.number(1) > 40.0);
    near(smear.number(25), 0.0);
}

#[test]
fn a_layer_from_a_helper_points_at_the_line_that_called_it() {
    let f = film("const card = (name) => {\n  solid({ name });\n};\ncard('a');\ncard('b');\n[1, 2].forEach((n) => {\n  text(`t${n}`);\n});\ngradient();");
    assert_eq!(
        f.layers.iter().map(|l| (l.name.as_str(), l.line)).collect::<Vec<_>>(),
        [("a", Some(4)), ("b", Some(5)), ("t1", Some(7)), ("t2", Some(7)), ("Gradient", Some(9))]
    );
}

#[test]
fn groups_hold_layers_and_pass_on_their_span() {
    let f = film("film({ duration: 9 }); group({ at: 2, to: 4 }, () => { solid(); text('Inside', { at: 3 }); }); solid();");
    assert_eq!(f.layers.len(), 2);
    let Kind::Group { layers } = &f.layers[0].kind else { panic!() };
    assert_eq!((layers[0].at, layers[0].to, layers[1].at, layers[1].to), (2.0, 4.0, 3.0, 4.0));
    assert_eq!(f.walk().iter().map(|(d, _)| *d).collect::<Vec<_>>(), [0, 1, 1, 0]);
}

#[test]
fn a_film_is_the_same_on_every_run() {
    let source = "for (let i = 0; i < 20; i++) solid({ rotation: Math.random() * 360 });";
    let values = || film(source).layers.iter().map(|l| l.rotation.number(0)).collect::<Vec<_>>();
    assert_eq!(values(), values());
    assert_ne!(values()[0], values()[1]);
}

#[test]
fn errors_name_the_line_and_the_fix() {
    for (source, line, words) in [
        ("film();\nsolid({ colour: '#fff' });", 2, "Did you mean 'color'?"),
        ("\n\nadjustment([grade({ contrst: 1 })]);", 3, "Did you mean 'contrast'?"),
        ("solid({ color: 'blue' });", 1, "must be a colour such as '#d4af37'"),
        ("solid({ at: 3, to: 2 });", 1, "The end must come later"),
        ("\nsolid({ opacity: keys([0, 0], [1, 1, 'fast']) });", 2, "There is no ease 'fast'"),
        ("adjustment(look('noir'));", 1, "There is no look 'noir'"),
        ("video();", 1, "needs a file first"),
        ("film({ size: [1081, 1920] });", 1, "even whole numbers"),
        ("text('a', { reveal: 'word' });", 1, "Did you mean 'words'?"),
        ("solid({ to: 1, for: 1 });", 1, "Keep one"),
        ("solid({ rotation: t => 'a' });", 1, "solid rotation at 0 s must be a number"),
        ("const a = 1;\nnothing();", 2, "nothing is not defined"),
        ("const a = 1;\nsolid({;", 2, ""),
        ("solid({ to: 2 });\nsolid({ to: 2, rotation: t => t.x.y });", 2, "solid rotation"),
        ("adjustment(grade({ warmth: 1.001 }));", 1, "must be 1 or less"),
        ("adjustment(grade({ warmth: 3 }));", 1, "must be 1 or less"),
        ("solid({ at: keys([0, 0], [1, 1]) });", 1, "must be a number"),
    ] {
        let e = error(source);
        assert_eq!(e.line, Some(line), "{source}\n{e}");
        assert!(e.message.contains(words), "{source}\n{e}");
    }
}

#[test]
fn a_loop_that_never_ends_stops() {
    let e = error("while (true) {}");
    assert!(e.message.contains("loop that never ends"), "{e}");
}

#[test]
fn a_film_can_import_files_and_read_json() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(dir.path().join(name), text).unwrap();
    std::fs::create_dir(dir.path().join("brand")).unwrap();
    write("brand/style.js", "import { ink } from './ink.js';\nexport const title = (words, o) => text(words, { color: ink, ...o });");
    write("brand/ink.js", "export const ink = '#ff0000';");
    write("words.json", r#"["One", "Two"]"#);
    write("film.js", "import { title } from './brand/style.js';\nfor (const w of json('words.json')) title(w);");
    let loaded = native_editor_core::load(&dir.path().join("film.js"), std::rc::Rc::new(native_editor_core::Deaf)).unwrap();
    assert_eq!(loaded.film.layers.len(), 2);
    assert_eq!(loaded.files.len(), 3);
    let Kind::Text(t) = &loaded.film.layers[1].kind else { panic!() };
    assert_eq!((t.text.as_str(), t.color.at::<4>(0)), ("Two", [1.0, 0.0, 0.0, 1.0]));

    write("brand/style.js", "\n\nexport const title = (words) => text(words, { colr: 1 });");
    let e = native_editor_core::load(&dir.path().join("film.js"), std::rc::Rc::new(native_editor_core::Deaf)).unwrap_err();
    assert_eq!((e.file.as_deref(), e.line), (Some("brand/style.js"), Some(3)));
    write("film.js", "import { a } from './none.js';");
    assert!(native_editor_core::load(&dir.path().join("film.js"), std::rc::Rc::new(native_editor_core::Deaf)).unwrap_err().message.contains("none.js"));
}

#[test]
fn the_film_survives_a_trip_through_json() {
    let f = film(
        "film({ duration: 2 }); group(() => { video('a.mp4', { mask: { video: 'b.mov' } }); ellipse({ mask: { shape: 'rect', size: 10 } }); }); adjustment(look('mono'));",
    );
    let text = serde_json::to_string(&f).unwrap();
    let back: Film = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), text);
}

/// Hears a drum each second in every file.
struct Steady;

impl Ears for Steady {
    fn hear(&self, _: &Path) -> Result<Arc<String>, String> {
        let level = vec![0.5; 6000];
        let hits: Vec<_> = (0..60).map(|s| (s, 1.0)).collect();
        Ok(Arc::new(serde_json::json!({ "rate": 100, "levels": { "all": level, "low": level, "mid": level, "high": level }, "hits": hits }).to_string()))
    }
}

#[test]
fn every_code_sample_in_the_docs_runs() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut count = 0;
    for page in ["README.md", "docs/language.md", "docs/clips.md", "docs/sound.md", "docs/packs.md"] {
        let text = std::fs::read_to_string(top.join(page)).unwrap();
        for block in text.split("```js\n").skip(1).map(|b| b.split("```").next().unwrap()) {
            // A sample that imports a file needs that file. The example film covers those.
            if !block.contains("import ") {
                run_with(block, Path::new("film.js"), Rc::new(Steady)).unwrap_or_else(|e| panic!("{page}: {e}\n{block}"));
                count += 1;
            }
        }
    }
    assert!(count >= 12, "only {count} samples ran");
}
