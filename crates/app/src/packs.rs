//! Makes, checks, links and adds packs.

use anyhow::{Context, Result, bail};
use native_editor_core::{
    Film, Shelf,
    packs::{self, FOLDER, LIST, Origin, Pack},
    run_with,
};
use native_editor_render::{Compositor, Gpu, export, sound};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
};

/// The files that a pack can hold. Everything else stays behind when a pack is added.
const KINDS: &[&str] = &["js", "json", "wgsl", "md", "txt", "ttf", "otf", "png", "jpg", "jpeg", "webp", "wav", "mp3", "m4a", "ogg", "mp4", "mov", "webm"];
const LARGEST: u64 = 300 << 20;

// ---------- New ----------
/// Writes a pack that works, for a person to change.
pub fn create(folder: &Path, name: Option<String>) -> Result<Pack> {
    let name = name.unwrap_or_else(|| folder.file_name().unwrap_or_default().to_string_lossy().to_lowercase().replace([' ', '_'], "-"));
    if !packs::is_pack_name(&name) {
        bail!("'{name}' cannot be the name of a pack. Use small letters, digits and dashes: --name my-titles");
    }
    if folder.join("pack.json").exists() {
        bail!("{} is already a pack", folder.display());
    }
    let write = |file: &str, text: &str| -> Result<()> {
        let path = folder.join(file);
        std::fs::create_dir_all(path.parent().unwrap_or(folder))?;
        if !path.exists() {
            std::fs::write(&path, text.replace("PACK", &name)).with_context(|| format!("Cannot write {}", path.display()))?;
        }
        Ok(())
    };
    write("pack.json", include_str!("../../../templates/pack/pack.json"))?;
    write("parts/hello.js", include_str!("../../../templates/pack/parts/hello.js"))?;
    write("effects/tilt.wgsl", include_str!("../../../templates/pack/effects/tilt.wgsl"))?;
    write("templates/start.js", include_str!("../../../templates/pack/templates/start.js"))?;
    write("README.md", include_str!("../../../templates/pack/README.md"))?;
    Pack::open(folder).map_err(|e| anyhow::anyhow!(e))
}

// ---------- Where the packs of a film are ----------
fn save(film: &Path, list: &BTreeMap<String, Origin>) -> Result<()> {
    std::fs::write(film.join(LIST), serde_json::to_string_pretty(list)? + "\n").with_context(|| format!("Cannot write {}", film.join(LIST).display()))
}

fn origins(film: &Path) -> Result<BTreeMap<String, Origin>> {
    packs::origins(film).map_err(|e| anyhow::anyhow!(e))
}

/// Uses a pack from its own folder. A change in the pack shows in the film at once.
pub fn link(film: &Path, folder: &Path) -> Result<Pack> {
    let pack = Pack::open(folder).map_err(|e| anyhow::anyhow!(e))?;
    let name = pack.manifest.name.clone();
    if film.join(FOLDER).join(&name).exists() {
        bail!("The film has its own copy of '{name}' in {}. Remove it first: native-editor pack remove {name}", film.join(FOLDER).join(&name).display());
    }
    let mut list = origins(film)?;
    let whole = folder.canonicalize()?;
    let path = film.canonicalize().ok().and_then(|f| near(&f, &whole)).unwrap_or(whole);
    list.insert(name, Origin { from: folder.display().to_string(), path: Some(path.display().to_string()), ..Default::default() });
    save(film, &list)?;
    Ok(pack)
}

/// A short relative path, when both folders are in the same project. Another computer then finds it too.
fn near(film: &Path, pack: &Path) -> Option<PathBuf> {
    let shared = film.ancestors().find(|a| pack.starts_with(a))?;
    let up = film.strip_prefix(shared).ok()?.components().count();
    (up <= 3).then(|| std::iter::repeat_n("..", up).collect::<PathBuf>().join(pack.strip_prefix(shared).unwrap_or(pack)))
}

pub fn remove(film: &Path, name: &str) -> Result<()> {
    let mut list = origins(film)?;
    let Some(origin) = list.remove(name) else { bail!("{} has no pack '{name}'. See the packs with: native-editor pack list", film.join(LIST).display()) };
    if origin.path.is_none() {
        // Only a copy that `pack add` made. A linked folder belongs to the person.
        let copy = film.join(FOLDER).join(name);
        std::fs::remove_dir_all(&copy).with_context(|| format!("Cannot remove {}", copy.display()))?;
    }
    save(film, &list)
}

// ---------- Add ----------
/// Copies a pack from a folder or a Git repository into the film, or onto the shelf for every film.
pub fn add(film: &Path, source: &str, shelf: bool, force: bool) -> Result<(Pack, PathBuf)> {
    let work = tempfile::tempdir()?;
    let local = Path::new(source);
    let (from, commit) = if local.is_dir() { (local.to_path_buf(), None) } else { fetch(source, work.path())? };
    let pack = Pack::open(&from).map_err(|e| anyhow::anyhow!(e))?;
    let name = pack.manifest.name.clone();
    let home = if shelf { packs::shelf_folder().context("HOME is not set")? } else { film.join(FOLDER) };
    let target = home.join(&name);
    if target.exists() && !force {
        bail!("{} is already there. Use --force to replace it", target.display());
    }
    // Copy to the side first, so a failure never leaves half a pack.
    std::fs::create_dir_all(&home)?;
    let beside = home.join(format!(".{name}.part"));
    let _ = std::fs::remove_dir_all(&beside);
    let mut size = 0;
    if let Err(e) = copy(&from, &beside, &mut size) {
        let _ = std::fs::remove_dir_all(&beside);
        return Err(e);
    }
    if target.exists() {
        std::fs::remove_dir_all(&target)?;
    }
    std::fs::rename(&beside, &target)?;
    if !shelf {
        let mut list = origins(film)?;
        list.insert(name, Origin { from: source.into(), path: None, version: Some(pack.manifest.version.clone()), commit });
        save(film, &list)?;
    }
    Ok((Pack::open(&target).map_err(|e| anyhow::anyhow!(e))?, target))
}

fn copy(from: &Path, to: &Path, size: &mut u64) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (name, kind) = (entry.file_name().to_string_lossy().into_owned(), entry.file_type()?);
        if name.starts_with('.') || kind.is_symlink() {
            continue; // a link could lead out of the pack
        }
        if kind.is_dir() {
            if !matches!(name.as_str(), "node_modules" | "target" | FOLDER) {
                copy(&entry.path(), &to.join(&name), size)?;
            }
            continue;
        }
        let known = Path::new(&name).extension().is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str()))
            || name.starts_with("LICENSE")
            || name.starts_with("OFL");
        if known {
            *size += entry.metadata()?.len();
            if *size > LARGEST {
                bail!("The pack is larger than {} MB", LARGEST >> 20);
            }
            std::fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// `owner/repo`, `owner/repo/folder`, or a full Git address. `@name` picks a tag or a branch.
#[derive(Debug, PartialEq, Eq)]
struct Address {
    urls: Vec<String>,
    folder: String,
    tag: Option<String>,
}

fn address(source: &str) -> Result<Address> {
    // The @ of a user, as in git@github.com, is before the path. The @ of a tag or a branch is after it.
    let path = source.find("://").map_or_else(
        || if source.starts_with("git@") { source.find(':').unwrap_or(0) } else { 0 },
        |i| source[i + 3..].find('/').map_or(source.len(), |s| i + 3 + s),
    );
    let (place, tag) = source[path..].find('@').map_or((source, None), |i| (&source[..path + i], Some(source[path + i + 1..].to_string())));
    if tag
        .as_ref()
        .is_some_and(|t| t.is_empty() || t.starts_with('-') || t.contains("..") || !t.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)))
    {
        bail!("'{source}' has no good name of a tag or a branch after @");
    }
    if place.starts_with("https://") || place.starts_with("git@") || place.starts_with("ssh://") {
        let (url, folder) = place
            .split_once("//")
            .and_then(|(scheme, rest)| rest.split_once("//").map(|(u, f)| (format!("{scheme}//{u}"), f.to_string())))
            .unwrap_or((place.to_string(), String::new()));
        return Ok(Address { urls: vec![url], folder, tag });
    }
    let parts: Vec<&str> = place.trim_matches('/').split('/').collect();
    let good = |p: &&str| !p.is_empty() && !p.starts_with('-') && *p != ".." && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    if parts.len() < 2 || !parts.iter().all(good) {
        bail!("There is no folder '{source}'. Give a folder, owner/repo for GitHub, or a full Git address");
    }
    let (owner, repo) = (parts[0], parts[1]);
    Ok(Address {
        urls: vec![format!("https://github.com/{owner}/{repo}.git"), format!("git@github.com:{owner}/{repo}.git")],
        folder: parts[2..].join("/"),
        tag,
    })
}

/// Gets one commit of a repository. Nothing from the repository runs.
fn fetch(source: &str, work: &Path) -> Result<(PathBuf, Option<String>)> {
    let a = address(source)?;
    let to = work.join("repo");
    let mut why = String::new();
    for url in &a.urls {
        let _ = std::fs::remove_dir_all(&to);
        let mut c = Command::new("git");
        c.args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.symlinks=false",
            "-c",
            "protocol.allow=never",
            "-c",
            "protocol.https.allow=always",
            "-c",
            "protocol.ssh.allow=always",
        ]);
        c.args(["clone", "--quiet", "--depth", "1", "--no-recurse-submodules"]);
        if let Some(t) = &a.tag {
            c.args(["--branch", t]);
        }
        let out = c
            .arg("--")
            .arg(url)
            .arg(&to)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes")
            .output()
            .context("git is not installed")?;
        if out.status.success() {
            let commit =
                Command::new("git").arg("-C").arg(&to).args(["rev-parse", "HEAD"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
            let folder = if a.folder.is_empty() { to.clone() } else { to.join(&a.folder) };
            if !folder.join("pack.json").is_file() {
                bail!("{source} has no pack.json{}", inside(&to).map_or(String::new(), |f| format!(". The repository has packs in: {f}")));
            }
            return Ok((folder, commit.filter(|c| !c.is_empty())));
        }
        // Git says the reason first, and advice after it.
        let said = String::from_utf8_lossy(&out.stderr);
        let reason =
            said.lines().find(|l| l.starts_with("ERROR:") || l.starts_with("fatal:") || l.contains("not found")).or(said.lines().next()).unwrap_or("no reason");
        why = reason.trim_start_matches("ERROR:").trim_start_matches("fatal:").trim().trim_end_matches('.').to_string();
    }
    bail!("Cannot get {source}: {why}")
}

/// The folders of a repository that hold a pack, to help a person who gave the wrong one.
fn inside(repo: &Path) -> Option<String> {
    let mut found = vec![];
    for a in std::fs::read_dir(repo).ok()?.flatten().filter(|e| e.path().is_dir()) {
        if a.path().join("pack.json").is_file() {
            found.push(a.path());
        }
        found.extend(std::fs::read_dir(a.path()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.join("pack.json").is_file()));
    }
    let names: Vec<_> = found.iter().filter_map(|p| p.strip_prefix(repo).ok()).map(|p| p.display().to_string()).collect();
    (!names.is_empty()).then(|| names.join(", "))
}

// ---------- Check ----------
#[derive(Debug, Serialize)]
pub struct Checked {
    pub name: String,
    pub kind: &'static str,
    pub problems: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<PathBuf>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub name: String,
    pub version: String,
    pub items: Vec<Checked>,
    /// The pack works, but a person who gets it could miss something.
    pub warnings: Vec<String>,
}

impl Report {
    pub fn ok(&self) -> bool {
        self.items.iter().all(|i| i.problems.is_empty())
    }
}

/// A picture with soft and hard parts, dark and bright, so an effect has something to change.
const SCENE: &str = "gradient({ colors: ['#22384f', '#c2683c', '#f3d08a'], angle: 70 }); ellipse({ size: 420, position: [380, 520], color: '#fff2d8' }); rect({ size: [360, 360], position: [720, 1080], rotation: 20, color: '#1d2a33' }); text('Aa', { size: 300, position: [500, 1500] });\n";

/// Draws everything in a pack, tall and wide, and says what does not work.
pub fn check(folder: &Path, pictures: Option<&Path>) -> Result<Report> {
    let pack = Pack::open(folder).map_err(|e| anyhow::anyhow!(e))?;
    let m = &pack.manifest;
    // A film beside the pack, in a place of its own, so the check leaves nothing behind.
    let desk = tempfile::tempdir()?;
    let origin = Origin { from: "check".into(), path: Some(folder.canonicalize()?.display().to_string()), ..Default::default() };
    save(desk.path(), &BTreeMap::from([(m.name.clone(), origin)]))?;
    let mut renderer = Compositor::new(Gpu::headless()?);
    renderer.set_root(desk.path());
    if let Some(p) = pictures {
        std::fs::create_dir_all(p)?;
    }
    let mut items = vec![];
    let head =
        |name: &str, size: &str| format!("import {{ {name} }} from '{}';\nfilm({{ size: {size}, fps: 30, duration: 6, background: '#20242a' }});\n", m.name);
    let mut see = |kind: &'static str, name: &str, sources: Vec<(String, Option<String>)>| {
        let mut problems = vec![];
        let mut picture = None;
        for (n, (source, plain)) in sources.iter().enumerate() {
            match draw(&mut renderer, desk.path(), source, plain.as_deref(), pictures.filter(|_| n == 0).map(|p| p.join(format!("{name}.png"))).as_deref()) {
                Ok(p) => problems.extend(p),
                Err(e) => problems.push(format!("{e:#}")),
            }
            if n == 0 {
                picture = pictures.map(|p| p.join(format!("{name}.png"))).filter(|p| p.exists());
            }
        }
        problems.sort();
        problems.dedup();
        items.push(Checked { name: name.into(), kind, problems, picture });
    };
    const SIZES: [&str; 2] = ["[1080, 1920]", "[1920, 1080]"];
    let empty = |size: &str| format!("film({{ size: {size}, fps: 30, duration: 6, background: '#20242a' }});");
    for (name, item) in m.parts.iter() {
        see("part", name, SIZES.iter().map(|s| (format!("{}{}", head(name, s), item.snippet), Some(empty(s)))).collect());
    }
    for (name, item) in m.effects.iter() {
        see(
            "effect",
            name,
            SIZES.iter().map(|s| (format!("{}{SCENE}adjustment({});", head(name, s), item.snippet), Some(format!("{}{SCENE}", empty(s))))).collect(),
        );
    }
    for (name, _) in m.looks.iter() {
        see("look", name, vec![(format!("{}{SCENE}adjustment({name}());", head(name, SIZES[0])), Some(format!("{}{SCENE}", empty(SIZES[0]))))]);
    }
    for (name, t) in m.templates.iter() {
        see("template", name, vec![(pack.read(&t.file).map_err(|e| anyhow::anyhow!(e))?.into_owned(), None)]);
    }
    let mut warnings = vec![];
    let has = |start: &str, folder: &Path| {
        std::fs::read_dir(folder).into_iter().flatten().flatten().any(|e| e.file_name().to_string_lossy().to_uppercase().starts_with(start))
    };
    if !has("README", folder) {
        warnings.push("The pack has no README, so people cannot see how to use it".into());
    }
    if !has("LICENSE", folder) {
        warnings.push(format!("The pack has no LICENSE file with the text of {}", m.license));
    }
    for font in &m.fonts {
        let home = folder.join(font).parent().map_or(folder.to_path_buf(), Path::to_path_buf);
        if !["OFL", "LICENSE"].iter().any(|l| has(l, &home)) {
            warnings.push(format!("The font {font} has no license file beside it"));
        }
    }
    Ok(Report { name: m.name.clone(), version: m.version.clone(), items, warnings })
}

/// Draws a film at a few moments. With `plain`, at least one of them must look different from it.
fn draw(renderer: &mut Compositor, root: &Path, source: &str, plain: Option<&str>, picture: Option<&Path>) -> Result<Vec<String>> {
    let film = |s: &str| -> Result<Film> { Ok(run_with(s, &root.join("film.js"), Rc::new(sound::Listener))?.film) };
    let it = film(source)?;
    let size = it.size.map(|v| v / 4 * 2);
    let target = export::screen(renderer, size);
    let mut problems = vec![];
    let before = match plain {
        Some(p) => {
            let empty = film(p)?;
            renderer.draw_to(&empty, 0, &target);
            Some(export::read(renderer, &target)?)
        }
        None => None,
    };
    let mut seen = before.is_none();
    let mut most = 0;
    for part in [2, 5, 9, 14, 25, 50, 75, 97] {
        problems.extend(renderer.draw_to(&it, it.frames() * part / 100, &target).iter().map(|p| p.message.clone()));
        let now = export::read(renderer, &target)?;
        let changed = before
            .as_ref()
            .map_or(1, |b| now.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0).filter(|(a, b)| a.iter().zip(*b).any(|(p, q)| p.abs_diff(*q) > 6)).count());
        seen |= changed > 50;
        // Keep the moment that shows the most.
        if let Some(p) = picture.filter(|_| changed > most || (before.is_none() && part == 50)) {
            most = changed;
            image::save_buffer(p, &now, size[0], size[1], image::ExtendedColorType::Rgba8)?;
        }
    }
    if !seen {
        problems.push("It changes nothing in the picture".into());
    }
    Ok(problems)
}

// ---------- List ----------
#[derive(Debug, Serialize)]
pub struct Listed {
    pub name: String,
    pub version: String,
    pub about: String,
    pub lives: &'static str,
    pub folder: Option<PathBuf>,
    pub from: Option<String>,
    pub parts: Vec<String>,
    pub effects: Vec<String>,
    pub looks: Vec<String>,
    pub templates: Vec<String>,
}

pub fn list(film: &Path) -> Result<(Vec<Listed>, Vec<String>)> {
    let shelf = Shelf::open(film);
    let from = origins(film)?;
    let names = |n: Vec<(&str, ())>| n.into_iter().map(|(n, ())| n.to_string()).collect();
    let made = shelf.packs.iter().map(|p| {
        let m = &p.manifest;
        Listed {
            name: m.name.clone(),
            version: m.version.clone(),
            about: m.about.clone(),
            lives: p.lives,
            folder: p.folder().map(Path::to_path_buf),
            from: from.get(&m.name).map(|o| o.from.clone()),
            parts: names(m.parts.iter().map(|(n, _)| (n, ())).collect()),
            effects: names(m.effects.iter().map(|(n, _)| (n, ())).collect()),
            looks: names(m.looks.iter().map(|(n, _)| (n, ())).collect()),
            templates: names(m.templates.iter().map(|(n, _)| (n, ())).collect()),
        }
    });
    Ok((made.collect(), shelf.broken.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_can_be_short_or_whole() {
        let a = address("urmzd/titles@v1.2.0").unwrap();
        assert_eq!(a.urls[0], "https://github.com/urmzd/titles.git");
        assert_eq!((a.folder.as_str(), a.tag.as_deref()), ("", Some("v1.2.0")));
        assert_eq!(address("urmzd/films/packs/titles").unwrap().folder, "packs/titles");
        assert_eq!(
            address("urmzd/films/packs/titles@feat/new-titles").unwrap(),
            Address { folder: "packs/titles".into(), tag: Some("feat/new-titles".into()), ..address("urmzd/films").unwrap() }
        );
        assert_eq!(
            address("git@github.com:urmzd/titles.git@v2").unwrap(),
            Address { urls: vec!["git@github.com:urmzd/titles.git".into()], folder: String::new(), tag: Some("v2".into()) }
        );
        assert_eq!(address("https://me@example.com/a.git").unwrap().tag, None);
        assert_eq!(address("https://example.com/a.git").unwrap(), Address { urls: vec!["https://example.com/a.git".into()], folder: String::new(), tag: None });
        assert_eq!(
            address("https://example.com/a.git//packs/b@main").unwrap(),
            Address { urls: vec!["https://example.com/a.git".into()], folder: "packs/b".into(), tag: Some("main".into()) }
        );
        assert_eq!(address("git@github.com:urmzd/titles.git").unwrap().urls, ["git@github.com:urmzd/titles.git"]);
    }

    #[test]
    fn an_address_cannot_carry_an_option_or_leave_the_repository() {
        for bad in ["titles", "a/b/../../c", "--upload-pack=x/y", "a/-b", "a/b@--x", "a/b@", "a/b@x..y", "a/b@x y", "a b/c", "file:///etc"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }
}
