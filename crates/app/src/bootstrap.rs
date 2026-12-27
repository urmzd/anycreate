//! `native-editor bootstrap`: agents on this computer learn to use the editor.
//!
//! The skills are part of the program, so they always describe this version. `bootstrap` writes them to a folder
//! that the editor owns, then asks anycontext to install them and to register the MCP server.

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::{path::PathBuf, process::Command};

const NAME: &str = "native-editor";
/// The skill that is named after the program comes first.
pub const SKILLS: &[(&str, &str)] =
    &[("native-editor", include_str!("../skills/native-editor/SKILL.md")), ("native-editor-packs", include_str!("../skills/native-editor-packs/SKILL.md"))];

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

/// Whether the installed copy of a skill is the one in this program.
pub fn is_current(skill: &str) -> bool {
    let text = SKILLS.iter().find(|(n, _)| *n == skill).map(|(_, t)| *t);
    home().ok().and_then(|h| std::fs::read_to_string(h.join(".agents/skills").join(skill).join("SKILL.md")).ok()).is_some_and(|t| Some(t.as_str()) == text)
}

pub fn mcp_server() -> Value {
    json!({ "mcpServers": { NAME: { "command": NAME, "args": ["mcp", "serve"] } } })
}

fn works(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok_and(|o| o.status.success())
}

/// `native-editor` when it is on PATH. Otherwise the full path of this program.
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
    for (name, text) in SKILLS {
        let folder = source(name)?;
        if !dry_run {
            std::fs::create_dir_all(&folder).with_context(|| format!("Cannot make {}", folder.display()))?;
            std::fs::write(folder.join("SKILL.md"), text)?;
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
        for (name, text) in SKILLS {
            assert!(text.starts_with(&format!("---\nname: {name}\ndescription: ")), "{name}");
            assert!(text.contains("Use when") && text.contains("Do NOT use"), "{name}");
        }
    }
}
