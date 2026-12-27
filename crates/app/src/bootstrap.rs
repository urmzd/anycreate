//! `anycreate bootstrap`: agents on this computer learn to use the editor.
//!
//! The skills are part of the program, so they always describe this version. `bootstrap` writes them to a folder
//! that the editor owns, then asks anycontext to install them and to register the MCP server.

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command};

const NAME: &str = "anycreate";
macro_rules! skill {
    ($name:literal: $($file:literal),+ $(,)?) => { ($name, &[$(($file, include_str!(concat!("../skills/", $name, "/", $file)))),+]) };
}

/// Each skill with its files. `SKILL.md` comes first, and so does the skill that is named after the program.
pub const SKILLS: &[(&str, &[(&str, &str)])] = &[
    skill!("anycreate": "SKILL.md"),
    skill!("anycreate-packs": "SKILL.md"),
    skill!("edit-montage":
        "SKILL.md",
        "references/story.md", "references/sound.md", "references/picture.md",
        "scripts/montage.py", "scripts/sheet.py", "scripts/pick.py", "scripts/stems.py", "scripts/hear.py", "scripts/transcribe.py", "scripts/align.py",
        "scripts/check.py", "scripts/masks.py", "scripts/vision.swift",
    ),
];

#[derive(Debug, Serialize)]
pub struct Skill {
    pub name: &'static str,
    /// The copy that the editor owns. anycontext installs from here.
    pub source: String,
    /// The installed skill is the one in this program.
    pub current: bool,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub command: String,
    pub ok: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub dry_run: bool,
    pub anycontext: bool,
    pub skills: Vec<Skill>,
    pub steps: Vec<Step>,
    /// For a tool that anycontext does not manage.
    pub mcp_server: Value,
}

fn home() -> Result<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).context("HOME is not set")
}

fn source(skill: &str) -> Result<PathBuf> {
    let data = match std::env::var_os("XDG_DATA_HOME").filter(|d| !d.is_empty()) {
        Some(d) => PathBuf::from(d),
        None => home()?.join(".local/share"),
    };
    Ok(data.join(NAME).join("skills").join(skill))
}

/// Whether every file of the installed copy is the one in this program.
pub fn is_current(skill: &str) -> bool {
    let Some((_, files)) = SKILLS.iter().find(|(n, _)| *n == skill) else { return false };
    let Ok(folder) = home().map(|h| h.join(".agents/skills").join(skill)) else { return false };
    files.iter().all(|(file, text)| std::fs::read_to_string(folder.join(file)).is_ok_and(|t| t == *text))
}

pub fn mcp_server() -> Value {
    json!({ "mcpServers": { NAME: { "command": NAME, "args": ["mcp", "serve"] } } })
}

fn works(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// `anycreate` when it is on PATH. Otherwise the full path of this program.
fn command() -> String {
    if works(NAME) { NAME.into() } else { std::env::current_exe().map_or(NAME.into(), |p| p.to_string_lossy().into_owned()) }
}

/// Safe to run again. `force` replaces a different skill with the same name, which anycontext otherwise keeps.
pub fn bootstrap(force: bool, dry_run: bool) -> Result<Report> {
    let anycontext = works("anycontext");
    let mut steps = vec![];
    let mut run = |args: &[&str], may_fail: bool| {
        let shown = args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.to_string() }).collect::<Vec<_>>().join(" ");
        let (ok, detail) = if dry_run {
            (true, "not run".into())
        } else {
            match Command::new("anycontext").args(args).output() {
                Ok(o) if o.status.success() => (true, String::new()),
                Ok(o) => (may_fail, String::from_utf8_lossy(&o.stderr).lines().rfind(|l| !l.trim().is_empty()).unwrap_or("").trim().to_string()),
                Err(e) => (may_fail, e.to_string()),
            }
        };
        steps.push(Step { command: format!("anycontext {shown}"), ok, detail });
    };
    for (name, files) in SKILLS {
        let folder = source(name)?;
        for (file, text) in files.iter().filter(|_| !dry_run) {
            let target = folder.join(file);
            let parent = target.parent().unwrap_or(&folder);
            std::fs::create_dir_all(parent).with_context(|| format!("Cannot make {}", parent.display()))?;
            std::fs::write(target, text)?;
        }
        if anycontext {
            if force {
                run(&["manage", "remove", name], true);
            }
            run(&["manage", "add", &folder.to_string_lossy(), "--all-tools"], false);
            run(&["manage", "update", name], false);
        }
    }
    if anycontext {
        run(&["mcp", "add", NAME, "--command", &command(), "--args", "mcp serve"], false);
    }
    let skills = SKILLS
        .iter()
        .map(|(name, _)| Ok(Skill { name, source: source(name)?.join("SKILL.md").display().to_string(), current: is_current(name) }))
        .collect::<Result<_>>()?;
    Ok(Report { dry_run, anycontext, skills, steps, mcp_server: mcp_server() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_has_its_name_and_says_when_to_use_it() {
        for (name, files) in SKILLS {
            let (first, text) = files[0];
            assert_eq!(first, "SKILL.md");
            assert!(text.starts_with(&format!("---\nname: {name}\ndescription: ")), "{name}");
            assert!(text.contains("Use when") && text.contains("Do NOT use"), "{name}");
        }
    }

    #[test]
    fn every_file_of_a_skill_is_part_of_the_program() {
        for (name, files) in SKILLS {
            let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("skills").join(name);
            let mut found = 0;
            for place in [folder.clone(), folder.join("references"), folder.join("scripts")] {
                for file in std::fs::read_dir(&place).into_iter().flatten().flatten().filter(|f| f.path().is_file()) {
                    let path = file.path().strip_prefix(&folder).unwrap().to_string_lossy().into_owned();
                    assert!(files.iter().any(|(f, _)| *f == path), "{name}/{path} is not in SKILLS");
                    found += 1;
                }
            }
            assert_eq!(found, files.len(), "{name}");
        }
    }
}
