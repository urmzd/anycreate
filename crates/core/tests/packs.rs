//! What a pack can do, and what it must not do.

use anycreate_core::{Arrive, Film, Kind, Shelf, packs::Pack, run};
use std::path::{Path, PathBuf};

struct Desk(tempfile::TempDir);

impl Desk {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    fn write(&self, file: &str, text: &str) -> PathBuf {
        let path = self.0.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
    /// A pack `mine` with one part, whose code is `body`.
    fn pack(&self, body: &str) {
        self.write("packs/mine/pack.json", r##"{ "format": 1, "name": "mine", "version": "1.0.0", "about": "a", "author": "b", "license": "MIT",
            "parts": { "card": { "about": "A card", "file": "card.js", "main": "title", "length": 2, "snippet": "card('a')", "options": {
                "title": { "type": "text", "default": "Title", "about": "" }, "size": { "type": "number", "default": 10, "min": 1, "about": "" },
                "color": { "type": "color", "default": "#ffffff", "about": "" }, "picture": { "type": "path", "default": null, "about": "" } } } },
            "effects": { "dim": { "about": "Darker", "file": "dim.wgsl", "main": "by", "snippet": "dim(0.5)", "options": { "by": { "type": "number", "default": 0.5, "about": "" } } } },
            "looks": { "flat": { "about": "Flat", "grade": { "contrast": 0.8 }, "vignette": { "strength": 0 } } } }"##);
        self.write("packs/mine/card.js", body);
        self.write("packs/mine/dim.wgsl", "fn effect(uv: vec2f) -> vec4f { return src(uv) * (1.0 - P.by * P.amount); }");
    }
    fn run(&self, source: &str) -> Result<Film, String> {
        run(source, &self.0.path().join("film.js")).map(|l| l.film).map_err(|e| e.to_string())
    }
    fn ok(&self, source: &str) -> Film {
        self.run(source).unwrap_or_else(|e| panic!("{e}\n{source}"))
    }
    #[track_caller]
    fn fails(&self, source: &str, words: &str) {
        let e = self.run(source).expect_err("it must fail");
        assert!(e.contains(words), "{e}\n{source}");
    }
}
const CARD: &str = "export default ({ title, size, color, at, to, length, film }) => { rect({ size: [film.width, size], color, scale: (t, l) => [l.progress, 1] }); text(`${title} ${length}`, { at: at + 0.5 }); };";

#[test]
fn a_part_acts_like_a_layer() {
    let d = Desk::new();
    d.pack(CARD);
    let f = d.ok("import { card, dim, flat } from 'mine';\nfilm({ duration: 9 });\ncard('Hi', { at: 1, size: 20, opacity: 0.5, name: 'First' });\ncard();\nadjustment([dim(0.3), dim({ at: 2 })]);\nadjustment(flat({ amount: 0.5 }));");
    let [a, b, c, ..] = &f.layers[..] else { panic!() };
    assert_eq!((a.name.as_str(), a.at, a.to, a.part.as_deref(), a.line), ("First", 1.0, 3.0, Some("mine/card"), Some(3)));
    assert_eq!((b.name.as_str(), b.at, b.to), ("Card", 0.0, 2.0));
    assert_eq!(a.opacity.number(40), 0.5);
    let Kind::Group { layers } = &a.kind else { panic!() };
    let Kind::Text(t) = &layers[1].kind else { panic!() };
    assert_eq!((t.text.as_str(), layers[1].at, layers[1].to), ("Hi 2", 1.5, 3.0));
    assert_eq!(c.effects[0].kind, "mine/dim");
    assert!(c.effects[0].code.as_ref().unwrap().contains("P.by"));
}

#[test]
fn a_pack_gets_the_checks_of_the_library() {
    let d = Desk::new();
    d.pack(CARD);
    let with = |line: &str| format!("import {{ card, dim }} from 'mine';\nfilm({{ duration: 4 }});\n{line}");
    d.fails(&with("card({ titel: 'a' });"), "Line 3: card has no option 'titel'. Did you mean 'title'?");
    d.fails(&with("card({ size: 0 });"), "Line 3: card size must be 1 or more");
    d.fails(&with("card({ color: 'red' });"), "must be a colour");
    d.fails(&with("card(5);"), "card title must be text in quotes");
    d.fails(&with("adjustment(dim({ bye: 1 }));"), "Did you mean 'by'?");
    d.fails(&with("card({ at: 3, to: 1 });"), "The end must come later");
    d.fails("import { card } from 'mine';\ncard();\nfilm({ duration: 3 });", "Line 3: Call film before card on line 2");
    d.fails("import { card } from 'yours';", "There is no pack 'yours' here");
    d.fails("import { nothing } from 'mine';", "nothing");
}

#[test]
fn a_mistake_inside_a_pack_names_the_file_of_the_pack() {
    let d = Desk::new();
    d.pack("export default () => {\n  solid({ colour: 1 });\n};");
    d.fails("import { card } from 'mine';\ncard();", "pack:mine/card.js line 2: solid has no option 'colour'");
}

#[test]
fn a_pack_cannot_leave_its_folder() {
    let d = Desk::new();
    d.write("secret.json", "[1]");
    d.write("packs/mine/data.json", "[7]");
    let film = "import { card } from 'mine';\nfilm({ duration: 3 });\ncard({ picture: 'mine.jpg' });";
    for (code, words) in [
        ("json('../../secret.json')", "can only use its own files"),
        ("json('/etc/hosts')", "can only use its own files"),
        ("image('/etc/a.png')", "can only use its own files"),
        ("video('a/../../../b.mp4')", "can only use its own files"),
        ("audio('../b.wav')", "can only use its own files"),
        ("solid({ mask: { video: '../../b.mp4' } })", "can only use its own files"),
        ("solid({ rotation: () => json('../../secret.json')[0] })", "can only use its own files"),
        ("asset('../../film.js')", "can only use its own files"),
        ("film({})", "calls film"),
        ("__read('secret.json')", "__read is not defined"),
        ("eval('1')", "eval is not defined"),
        ("(() => {}).constructor('return 1')()", "not a function"),
        ("(function* () {}).constructor('yield 1')()", "not a function"),
        ("(async () => {}).constructor('return 1')()", "not a function"),
    ] {
        d.pack(&format!("export default ({{ asset }}) => {{ {code}; }};"));
        d.fails(film, words);
    }
    for (code, words) in [
        ("import x from '../../film.js'; export default () => {};", "can only import its own files"),
        ("import fs from 'fs'; export default () => {};", "no pack 'fs'"),
    ] {
        d.pack(code);
        d.fails(film, words);
    }
    // Its own files, and a file that the film handed over, are fine.
    d.pack(
        "export default ({ picture, asset }) => { image(picture); image('logo.png'); image(asset('logo.png')); solid({ rotation: json('data.json')[0] }); };",
    );
    let f = d.ok(film);
    let Kind::Group { layers } = &f.layers[0].kind else { panic!() };
    let sources: Vec<_> = layers.iter().filter_map(|l| if let Kind::Image { source, .. } = &l.kind { Some(source.as_str()) } else { None }).collect();
    assert_eq!(sources, ["mine.jpg", "packs/mine/logo.png", "packs/mine/logo.png"]);
    assert_eq!(layers[3].rotation.number(0), 7.0);
}

#[cfg(unix)]
#[test]
fn a_link_inside_a_pack_does_not_lead_out() {
    let d = Desk::new();
    d.pack(CARD);
    let outside = d.write("outside.js", CARD);
    std::fs::remove_file(d.0.path().join("packs/mine/card.js")).unwrap();
    std::os::unix::fs::symlink(outside, d.0.path().join("packs/mine/card.js")).unwrap();
    d.fails("import { card } from 'mine';", "outside the pack");
}

#[test]
fn a_manifest_says_what_is_wrong_with_it() {
    let d = Desk::new();
    let file = d.write("p/pack.json", "");
    let good = r#"{ "format": 1, "name": "p", "version": "1.0.0", "about": "a", "author": "b", "license": "MIT", "parts": { "card": { "about": "", "file": "a.js", "snippet": "card()", "options": {} } } }"#;
    d.write("p/a.js", CARD);
    for (from, to, words) in [
        ("", "", ""),
        ("\"format\": 1", "\"format\": 9", "update the editor"),
        ("\"format\": 1,", "", "needs \"format\": 1"),
        ("\"name\": \"p\"", "\"name\": \"My Pack\"", "small letters"),
        ("1.0.0", "1.0", "three numbers"),
        ("\"license\": \"MIT\"", "\"license\": \"\"", "license is empty"),
        ("\"license\": \"MIT\"", "\"licence\": \"MIT\"", "licence"),
        ("a.js", "b.js", "b.js"),
        ("a.js", "../a.js", "outside the pack"),
        ("\"card\": {", "\"solid\": {", "name of a built-in function"),
        ("card()", "crad()", "does not use it"),
        ("\"options\": {}", "\"options\": { \"opacity\": { \"type\": \"number\", \"default\": 1, \"about\": \"\" } }", "every part already has"),
        ("\"options\": {}", "\"options\": { \"a\": { \"type\": \"numbr\", \"default\": 1, \"about\": \"\" } }", "has the type 'numbr'"),
    ] {
        std::fs::write(&file, good.replacen(from, to, 1)).unwrap();
        match Pack::open(file.parent().unwrap()) {
            Ok(_) => assert_eq!(words, "", "{to} must fail"),
            Err(e) => assert!(!words.is_empty() && e.contains(words), "{e}"),
        }
    }
}

#[test]
fn the_built_in_pack_is_whole_and_every_file_is_part_of_the_program() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/basics");
    let (disk, built_in) = (Pack::open(&folder).unwrap(), anycreate_core::packs::find(Path::new("/nowhere"), "basics").unwrap());
    assert!(built_in.is_built_in() && built_in.problems().is_empty());
    let files = |p: &Pack| {
        p.manifest
            .parts
            .iter()
            .map(|(_, i)| i.file.clone())
            .chain(p.manifest.effects.iter().map(|(_, i)| i.file.clone()))
            .chain(p.manifest.templates.iter().map(|(_, t)| t.file.clone()))
            .collect::<Vec<_>>()
    };
    for f in files(&disk) {
        assert_eq!(disk.read(&f).unwrap(), built_in.read(&f).unwrap(), "{f}");
    }
    assert_eq!(files(&disk), files(&built_in));
}

#[test]
fn a_pack_beside_the_film_wins_over_the_built_in_one_and_a_broken_one_is_named() {
    let d = Desk::new();
    d.pack(CARD);
    d.write("packs/broken/pack.json", "{");
    let shelf = Shelf::open(d.0.path());
    assert!(shelf.packs.iter().any(|p| p.manifest.name == "mine" && p.lives == "film"));
    assert!(shelf.packs.iter().any(|p| p.manifest.name == "basics"));
    assert!(shelf.broken.iter().any(|b| b.contains("broken")));
    assert_eq!(shelf.find("card").unwrap().pack, Some("mine"));
    assert_eq!(shelf.find("solid").unwrap().pack, None);
    assert_eq!(shelf.snippet("flat").as_deref(), Some("adjustment(flat());"));
}

#[test]
fn spoken_lines_share_three_sizes_and_break_only_between_words() {
    let film = |words: &str| {
        run(
            &format!(
                "import {{ spokenLine }} from 'basics';\nfilm({{ size: [1080, 1920], duration: 4 }});\nspokenLine({words}, {{ before: [['she', 0.1]] }});"
            ),
            Path::new("film.js"),
        )
    };
    let mut sizes = vec![];
    for (words, lines) in [("[['lap', 1]]", "lap"), ("[['nobody', 1], ['stops', 2], ['her', 3]]", "nobody\nstops her"), ("[['unbreakable', 1]]", "unbreakable")]
    {
        let made = film(words).unwrap().film;
        let texts: Vec<_> = made.walk().into_iter().filter_map(|(_, l)| if let Kind::Text(t) = &l.kind { Some(t) } else { None }).collect();
        assert_eq!(texts.last().unwrap().text, lines);
        assert!(texts.iter().all(|t| t.arrive == Arrive::Fade));
        sizes.extend(texts.iter().map(|t| t.letter_size as u32));
    }
    sizes.sort();
    sizes.dedup();
    assert_eq!(sizes, [60, 120, 210]);
    assert!(film("[['incomprehensibilities', 1]]").unwrap_err().message.contains("too long for one line"));
}

#[test]
fn a_template_says_what_it_needs() {
    let d = Desk::new();
    let source = "const o = inputs({ title: { type: 'text', default: 'A', about: 'The title' }, size: { type: 'number', default: 5, max: 9 }, on: { type: 'flag', default: true }, at: { type: 'vec2', default: [1, 2] } });\nfilm({ duration: o.size }); text(o.title, { position: o.at, on: o.on });";
    let with = |pairs: &[(&str, &str)]| {
        let inputs = pairs.iter().map(|(k, v)| (k.to_string(), (*v).into())).collect();
        anycreate_core::run_with(source, &d.0.path().join("film.js"), anycreate_core::Setting { ears: std::rc::Rc::new(anycreate_core::Deaf), inputs })
            .map(|l| l.film)
            .map_err(|e| e.to_string())
    };
    let f = with(&[]).unwrap();
    assert_eq!((f.duration, f.inputs.len(), f.inputs[0].about.as_str()), (5.0, 4, "The title"));
    let f = with(&[("title", "7"), ("size", "3"), ("on", "false"), ("at", "10,20")]).unwrap();
    assert_eq!((f.layers[0].name.as_str(), f.duration, f.layers[0].on, f.layers[0].position.at::<2>(0)), ("7", 3.0, false, [10.0, 20.0]));
    assert!(with(&[("tilte", "x")]).unwrap_err().contains("Did you mean 'title'?"));
    assert!(with(&[("size", "12")]).unwrap_err().contains("must be 9 or less"));
    assert!(with(&[("size", "big")]).unwrap_err().contains("must be a number"));
}
