//! Runs the real program, in a folder and a home of its own.

use serde_json::{Value, json};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        let h = Self(tempfile::tempdir().unwrap());
        std::fs::create_dir_all(h.path("film")).unwrap();
        h
    }
    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }
    fn write(&self, name: &str, text: &str) {
        std::fs::create_dir_all(self.path(name).parent().unwrap()).unwrap();
        std::fs::write(self.path(name), text).unwrap();
    }
    fn command(&self, folder: &str) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_anycreate"));
        c.current_dir(self.path(folder)).env("HOME", self.0.path()).env_remove("XDG_DATA_HOME").env_remove("ANYCREATE_PACKS");
        c
    }
    fn run(&self, folder: &str, args: &[&str]) -> Output {
        self.command(folder).args(args).output().unwrap()
    }
    #[track_caller]
    fn ok(&self, folder: &str, args: &[&str]) -> String {
        let o = self.run(folder, args);
        assert!(o.status.success(), "{args:?}\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    }
    #[track_caller]
    fn json(&self, folder: &str, args: &[&str]) -> Value {
        serde_json::from_str(&self.ok(folder, &[args, &["--format", "json"]].concat())).unwrap()
    }
    #[track_caller]
    fn fails(&self, folder: &str, args: &[&str], words: &str) {
        let o = self.run(folder, args);
        let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(!o.status.success() && text.contains(words), "{args:?}\n{text}");
    }
    fn git(&self, folder: &str, args: &[&str]) {
        let o = Command::new("git")
            .current_dir(self.path(folder))
            .env("HOME", self.0.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "init.defaultBranch=main"])
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    }
}

#[test]
fn a_new_pack_works_linked_copied_and_on_the_shelf() {
    let h = Home::new();
    h.ok("", &["pack", "new", "my-titles"]);
    let report = h.json("", &["pack", "check", "my-titles", "--pictures", "seen"]);
    assert_eq!((&report["ok"], report["items"].as_array().unwrap().len()), (&json!(true), 3));
    assert!(h.path("seen/hello.png").exists() && h.path("seen/start.png").exists());
    let film = "import { hello } from 'my-titles';\nfilm({ duration: 2 });\nhello('Hi');\n";
    h.write("film/film.js", film);
    h.fails("film", &["check"], "There is no pack 'my-titles' here");

    // Linked: the pack stays where it is, and the path is short because both folders are in one place.
    assert_eq!(h.ok("film", &["pack", "link", "../my-titles"]).trim(), "import { hello, tilt } from 'my-titles';");
    assert_eq!(serde_json::from_str::<Value>(&std::fs::read_to_string(h.path("film/packs.json")).unwrap()).unwrap()["my-titles"]["path"], "../my-titles");
    h.ok("film", &["check"]);
    h.ok("film", &["frame", "--at", "1"]);
    assert_eq!(h.json("film", &["pack", "list"])["packs"].as_array().unwrap().iter().find(|p| p["name"] == "my-titles").unwrap()["lives"], "link");
    h.ok("film", &["pack", "remove", "my-titles"]);
    assert!(h.path("my-titles/pack.json").exists(), "a linked folder belongs to the person");
    h.fails("film", &["check"], "There is no pack");

    // Copied: only the files of the pack, and nothing hidden.
    h.write("my-titles/.env", "SECRET=1");
    h.write("my-titles/run.sh", "echo no");
    h.ok("film", &["pack", "add", "../my-titles"]);
    assert!(h.path("film/packs/my-titles/parts/hello.js").exists());
    assert!(!h.path("film/packs/my-titles/.env").exists() && !h.path("film/packs/my-titles/run.sh").exists());
    h.fails("film", &["pack", "add", "../my-titles"], "already there");
    h.ok("film", &["pack", "add", "../my-titles", "--force"]);
    h.ok("film", &["check"]);
    h.ok("film", &["pack", "remove", "my-titles"]);
    assert!(!h.path("film/packs/my-titles").exists());

    // On the shelf: every film of this person has it.
    h.ok("", &["pack", "add", "my-titles", "--shelf"]);
    assert!(h.path(".local/share/anycreate/packs/my-titles/pack.json").exists());
    h.ok("film", &["check"]);

    // A shared folder works too.
    std::fs::remove_dir_all(h.path(".local/share/anycreate/packs")).unwrap();
    h.write("shared/x.txt", "");
    std::fs::rename(h.path("my-titles"), h.path("shared/my-titles")).unwrap();
    assert!(h.command("film").arg("check").env("ANYCREATE_PACKS", h.path("shared")).status().unwrap().success());
}

#[test]
fn a_pack_with_a_mistake_fails_its_check() {
    let h = Home::new();
    h.ok("", &["pack", "new", "p"]);
    h.write("p/parts/hello.js", "export default ({ word }) => { text(word, { sise: 4 }); };");
    h.fails("", &["pack", "check", "p"], "Did you mean 'size'?");
    h.write("p/parts/hello.js", "export default () => {};");
    h.fails("", &["pack", "check", "p"], "It changes nothing in the picture");
    h.write("p/effects/tilt.wgsl", "fn effect(uv: vec2f) -> vec4f { return nope(uv); }");
    h.fails("", &["pack", "check", "p"], "nope");
    h.fails("", &["pack", "new", "Bad Name!"], "small letters");
    h.fails("", &["pack", "add", "nowhere"], "Give a folder, owner/repo for GitHub");
}

#[test]
fn a_repository_can_hold_a_pack() {
    // Git itself is real here. Only the address is local, so the test needs no network.
    let h = Home::new();
    h.ok("", &["pack", "new", "repo/packs/lines", "--name", "lines"]);
    h.git("repo", &["init", "--quiet"]);
    h.git("repo", &["add", "."]);
    h.git("repo", &["commit", "--quiet", "-m", "a"]);
    h.git("repo", &["tag", "v1.0.0"]);
    h.write(".gitconfig", &format!("[url \"file://{}\"]\n  insteadOf = https://packs.test/lines.git\n", h.path("repo").display()));
    // The editor allows only https and ssh. A local address stays closed, even through a Git setting.
    h.fails("film", &["pack", "add", "https://packs.test/lines.git//packs/lines@v1.0.0"], "transport 'file' not allowed");
}

#[test]
fn a_template_makes_one_film_or_many() {
    let h = Home::new();
    assert!(h.ok("film", &["init", "--list"]).contains("basics/reel"));
    h.fails("film", &["init", "--template", "reeel"], "There is no template");
    h.ok("film", &["init", "--template", "basics/reel"]);
    h.write("film/small.js", "const { name, tone } = inputs({ name: { type: 'text', default: 'A' }, tone: { type: 'color', default: '#102030' } });\nfilm({ size: [64, 64], duration: 0.2 });\nsolid(tone); text(name, { size: 20 });");
    assert_eq!(h.json("film", &["check", "small.js", "--set", "name=Zed"])["inputs"][0]["value"], "Zed");
    h.fails("film", &["check", "small.js", "--set", "nmae=Zed"], "Did you mean 'name'?");
    h.write("film/rows.json", r##"[{ "name": "One / two" }, { "name": "Three", "tone": "#ff0000" }]"##);
    h.fails("film", &["render", "small.js", "--data", "rows.json", "-o", "out.mp4"], "Every row would write");
    let made = h.json("film", &["render", "small.js", "--data", "rows.json", "-o", "out/{n}-{name}.mp4"]);
    assert_eq!(made["films"].as_array().unwrap().len(), 2);
    assert!(h.path("film/out/1-One---two.mp4").exists() && h.path("film/out/2-Three.mp4").exists());
}

#[test]
fn agents_get_the_skills_and_the_server() {
    let h = Home::new();
    // Without anycontext on PATH, bootstrap writes the skills and says how to go on.
    let o = h.command("film").args(["bootstrap", "--format", "json"]).env("PATH", "/usr/bin:/bin").output().unwrap();
    let report: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert!(o.status.success() && report["anycontext"] == false);
    for s in ["anycreate/SKILL.md", "anycreate-packs/SKILL.md", "edit-montage/SKILL.md", "edit-montage/references/story.md", "edit-montage/scripts/pick.py"] {
        assert!(h.path(&format!(".local/share/anycreate/skills/{s}")).exists(), "{s}");
    }
    assert_eq!(h.json("film", &["mcp", "tools"])["tools"].as_array().unwrap().len(), 3);

    h.write("film/film.js", "film({ size: [64, 64], duration: 1 });\nsolid('#ff0000');");
    let mut server = h.command("film").args(["mcp", "serve"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let ask = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "look", "arguments": { "film": "film.js", "at": [0.5] } } }),
    ];
    let mut pipe = server.stdin.take().unwrap();
    ask.iter().for_each(|m| writeln!(pipe, "{m}").unwrap());
    drop(pipe);
    let out = server.wait_with_output().unwrap();
    let answers: Vec<Value> = String::from_utf8(out.stdout).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers.len(), 2);
    assert_eq!(answers[1]["result"]["content"][1]["mimeType"], "image/jpeg");
}

#[test]
fn the_small_verbs_answer_as_the_other_tools_do() {
    let h = Home::new();
    assert_eq!(h.ok("", &["version"]).trim(), format!("anycreate v{}", env!("CARGO_PKG_VERSION")));
    assert_eq!(h.json("", &["version"])["name"], "anycreate");
    assert!(h.ok("", &["completions", "zsh"]).contains("#compdef anycreate"));
    assert!(h.ok("", &["library", "titleCard"]).contains("import { titleCard } from 'basics';"));
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/anycreate/SKILL.md").exists());
}
