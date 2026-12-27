//! Packs: parts, effects, looks and templates that people share. A pack is a folder with a `pack.json`.

use crate::library::{LIB, Look, Opt, Options, Ordered};
use serde::{Deserialize, Serialize};
use std::{
    borrow::Cow,
    collections::BTreeMap,
    path::{Component, Path, PathBuf},
    sync::LazyLock,
};

/// The form of `pack.json` that this version reads.
pub const FORMAT: u32 = 1;
/// The folder beside a film that holds its packs.
pub const FOLDER: &str = "packs";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub format: u32,
    pub name: String,
    pub version: String,
    pub about: String,
    pub author: String,
    pub license: String,
    /// Font files that the parts use.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<String>,
    /// Functions that add layers, such as a title card.
    #[serde(default)]
    pub parts: Ordered<Item>,
    /// Effects, each one WGSL function.
    #[serde(default)]
    pub effects: Ordered<Item>,
    #[serde(default)]
    pub looks: Ordered<Look>,
    /// Whole films to start from.
    #[serde(default)]
    pub templates: Ordered<Template>,
}

/// A part or an effect. It describes its options like the library does, so it gets the same checks and the same help.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub about: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
    pub snippet: String,
    #[serde(default)]
    pub options: Options,
    /// How long a part runs when the film does not say, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    /// How many times an effect runs, one after the other.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passes: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Template {
    pub about: String,
    pub file: String,
}

#[derive(Debug, Clone)]
enum Place {
    BuiltIn(&'static [(&'static str, &'static str)]),
    Folder(PathBuf),
}

#[derive(Debug, Clone)]
pub struct Pack {
    pub manifest: Manifest,
    place: Place,
    /// Where it was found: `film`, `link`, `folder`, `shelf` or `built in`.
    pub lives: &'static str,
    /// The start of every file name of the pack, as the film uses it.
    base: Option<PathBuf>,
}

macro_rules! built_in {
    ($pack:literal: $($file:literal),+ $(,)?) => { &[$(($file, include_str!(concat!("../packs/", $pack, "/", $file)))),+] };
}

/// The pack that is always there.
static BASICS: LazyLock<Pack> = LazyLock::new(|| {
    let files: &[(&str, &str)] = built_in!("basics":
        "pack.json",
        "parts/title-card.js", "parts/lower-third.js", "parts/captions.js", "parts/spoken-line.js", "parts/big-words.js", "parts/count-up.js", "parts/progress.js", "parts/end-card.js",
        "effects/dream.wgsl", "effects/duotone.wgsl", "effects/halftone.wgsl", "effects/scanlines.wgsl",
        "templates/reel.js", "templates/talk.js",
    );
    let manifest = serde_json::from_str(files[0].1).expect("the basics pack is part of the program and has a test");
    Pack { manifest, place: Place::BuiltIn(files), lives: "built in", base: None }
});

impl Pack {
    /// Opens a pack folder and checks that it is whole.
    pub fn open(folder: &Path) -> Result<Self, String> {
        let file = folder.join("pack.json");
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let format = serde_json::from_str::<serde_json::Value>(&text).map_err(|e| format!("{}: {e}", file.display()))?["format"].as_u64();
        match format {
            Some(f) if f == FORMAT as u64 => {}
            Some(f) if f > FORMAT as u64 => return Err(format!("{} has format {f}. This editor reads format {FORMAT}, so update the editor", file.display())),
            _ => return Err(format!("{} needs \"format\": {FORMAT}", file.display())),
        }
        let manifest = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display()))?;
        let pack = Self { manifest, place: Place::Folder(folder.to_path_buf()), lives: "folder", base: Some(folder.to_path_buf()) };
        match pack.problems().into_iter().next() {
            Some(p) => Err(format!("{}: {p}", file.display())),
            None => Ok(pack),
        }
    }

    pub fn is_built_in(&self) -> bool {
        matches!(self.place, Place::BuiltIn(_))
    }

    /// The folder, for a pack that is on disk.
    pub fn folder(&self) -> Option<&Path> {
        match &self.place {
            Place::Folder(f) => Some(f),
            Place::BuiltIn(_) => None,
        }
    }

    /// Reads a text file of the pack. The path cannot leave the pack.
    pub fn read(&self, file: &str) -> Result<Cow<'static, str>, String> {
        if !is_inside(file) {
            return Err(format!("'{file}' is outside the pack {}", self.manifest.name));
        }
        match &self.place {
            Place::BuiltIn(files) => files
                .iter()
                .find(|(n, _)| *n == file)
                .map(|(_, t)| Cow::Borrowed(*t))
                .ok_or_else(|| format!("The pack {} has no file {file}", self.manifest.name)),
            Place::Folder(folder) => {
                let full = folder.join(file);
                // A link inside the pack must not lead out of it.
                let (real, home) = (full.canonicalize().map_err(|e| format!("{}: {e}", full.display()))?, folder.canonicalize().map_err(|e| e.to_string())?);
                if !real.starts_with(&home) {
                    return Err(format!("'{file}' is a link to a place outside the pack {}", self.manifest.name));
                }
                std::fs::read_to_string(&real).map(Cow::Owned).map_err(|e| format!("{}: {e}", full.display()))
            }
        }
    }

    /// The names that a film can import, with what they are.
    pub fn exports(&self) -> Vec<(&str, &str)> {
        let m = &self.manifest;
        m.parts.iter().map(|(n, _)| (n, "part")).chain(m.effects.iter().map(|(n, _)| (n, "effect"))).chain(m.looks.iter().map(|(n, _)| (n, "look"))).collect()
    }

    /// What is wrong with the manifest.
    pub fn problems(&self) -> Vec<String> {
        let m = &self.manifest;
        let mut out = vec![];
        if !is_pack_name(&m.name) {
            out.push(format!("the name '{}' must be small letters, digits and dashes", m.name));
        }
        if m.version.split('.').count() != 3 || !m.version.split('.').all(|p| p.parse::<u32>().is_ok()) {
            out.push(format!("the version '{}' must have three numbers, such as 1.0.0", m.version));
        }
        for (field, value) in [("about", &m.about), ("author", &m.author), ("license", &m.license)] {
            if value.trim().is_empty() {
                out.push(format!("{field} is empty"));
            }
        }
        let mut seen: Vec<&str> = vec![];
        for (name, kind) in self.exports() {
            if !is_function_name(name) {
                out.push(format!("the {kind} '{name}' must start with a small letter, and have only letters and digits"));
            }
            if LIB.is_function(name) {
                out.push(format!("the {kind} '{name}' has the name of a built-in function"));
            }
            if seen.contains(&name) {
                out.push(format!("two exports have the name '{name}'"));
            }
            seen.push(name);
        }
        if self.exports().is_empty() && m.templates.0.is_empty() {
            out.push("the pack has no part, effect, look or template".into());
        }
        for (kind, items) in [("part", &m.parts), ("effect", &m.effects)] {
            for (name, item) in items.iter() {
                if !item.snippet.contains(name) {
                    out.push(format!("the snippet of the {kind} {name} does not use it"));
                }
                if let Some(main) = item.main.as_ref().filter(|o| item.options.get(o).is_none() && o.as_str() != "at") {
                    out.push(format!("the {kind} {name} has main '{main}', but no option with that name"));
                }
                for (option, o) in item.options.iter() {
                    let shared = if kind == "part" { &LIB.common } else { &LIB.hit };
                    if shared.get(option).is_some() {
                        out.push(format!("the {kind} {name} has an option '{option}', which every {kind} already has"));
                    }
                    if !is_function_name(option) {
                        out.push(format!("the option '{option}' of {name} must start with a small letter, and have only letters and digits"));
                    }
                    let known: &[&str] = if kind == "part" {
                        &["number", "vec2", "color", "text", "flag", "choice", "path", "times", "list"]
                    } else {
                        &["number", "vec2", "color"]
                    };
                    if !known.contains(&o.kind.as_str()) {
                        out.push(format!("the option {option} of {name} has the type '{}'. Use {}", o.kind, known.join(", ")));
                    }
                    if o.kind == "choice" && o.choices.is_empty() {
                        out.push(format!("the option {option} of {name} is a choice with no choices"));
                    }
                }
            }
        }
        let files = m.parts.iter().map(|(_, i)| &i.file).chain(m.effects.iter().map(|(_, i)| &i.file)).chain(m.templates.iter().map(|(_, t)| &t.file));
        for file in files {
            if let Err(e) = self.read(file) {
                out.push(e);
            }
        }
        for font in &m.fonts {
            if !is_inside(font) || !self.folder().is_some_and(|f| f.join(font).is_file()) {
                out.push(format!("the font {font} is not in the pack"));
            }
        }
        out
    }

    /// The module that `import { ... } from 'name'` loads.
    pub(crate) fn module(&self) -> String {
        let name = &self.manifest.name;
        let mut out = String::new();
        for (i, (part, item)) in self.manifest.parts.iter().enumerate() {
            out += &format!("import p{i} from {:?};\nexport const {part} = __part({name:?}, {part:?}, p{i});\n", format!("pack:{name}/{}", item.file));
        }
        for (effect, _) in self.manifest.effects.iter() {
            out += &format!("export const {effect} = __packEffect({name:?}, {effect:?});\n");
        }
        for (look, _) in self.manifest.looks.iter() {
            out += &format!("export const {look} = __packLook({name:?}, {look:?});\n");
        }
        out
    }

    /// What the film language needs to know: the manifest, the code of the effects, and where the files are.
    pub(crate) fn for_script(&self) -> Result<String, String> {
        let code = self
            .manifest
            .effects
            .iter()
            .map(|(n, i)| Ok((n.to_string(), serde_json::Value::from(self.read(&i.file)?.into_owned()))))
            .collect::<Result<serde_json::Map<_, _>, String>>()?;
        let base = self.base.as_ref().map(|b| format!("{}/", b.display()));
        serde_json::to_string(&serde_json::json!({ "manifest": self.manifest, "code": code, "base": base })).map_err(|e| e.to_string())
    }
}

/// The file beside a film that says where its packs come from.
pub const LIST: &str = "packs.json";
/// More folders that hold packs, for example a shared drive. Separated like PATH.
pub const FOLDERS: &str = "ANYCREATE_PACKS";

/// Where a pack of a film comes from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    /// What a person gave to `pack add` or `pack link`.
    pub from: String,
    /// A folder that stays where it is. A copied pack has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
}

/// Reads `packs.json` beside a film. A film without packs has none.
pub fn origins(root: &Path) -> Result<BTreeMap<String, Origin>, String> {
    let file = root.join(LIST);
    match std::fs::read_to_string(&file) {
        Ok(t) => serde_json::from_str(&t).map_err(|e| format!("{}: {e}", file.display())),
        Err(_) => Ok(BTreeMap::new()),
    }
}

/// The folder with the packs that every film of this person can use.
pub fn shelf_folder() -> Option<PathBuf> {
    let set = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    Some(set("XDG_DATA_HOME").or_else(|| set("HOME").map(|h| h.join(".local/share")))?.join("anycreate/packs"))
}

/// The places where a pack can live, in the order in which the editor looks.
fn places(root: &Path, name: &str) -> Result<Vec<(&'static str, PathBuf)>, String> {
    let mut out = vec![("film", root.join(FOLDER).join(name))];
    if let Some(path) = origins(root)?.get(name).and_then(|o| o.path.clone()) {
        let folder = root.join(&path);
        if !folder.is_dir() {
            return Err(format!(
                "The pack '{name}' is linked to {}, but there is no folder. Link it again with: anycreate pack link <folder>",
                folder.display()
            ));
        }
        out.push(("link", folder));
    }
    out.extend(std::env::var_os(FOLDERS).iter().flat_map(std::env::split_paths).map(|f| ("folder", f.join(name))));
    out.extend(shelf_folder().map(|f| ("shelf", f.join(name))));
    Ok(out)
}

/// Finds the pack with a name: beside the film, where the film links to, in the shared folders, on the shelf, then built in.
pub fn find(root: &Path, name: &str) -> Result<Pack, String> {
    if is_pack_name(name) {
        for (lives, folder) in places(root, name)? {
            if !folder.join("pack.json").is_file() {
                continue;
            }
            let mut pack = Pack::open(&folder)?;
            if pack.manifest.name != name {
                return Err(format!("The folder {} holds the pack '{}', not '{name}'", folder.display(), pack.manifest.name));
            }
            pack.lives = lives;
            // Inside the film folder the paths stay short. Anywhere else they are whole.
            pack.base = Some(folder.strip_prefix(root).map(Path::to_path_buf).unwrap_or_else(|_| folder.canonicalize().unwrap_or(folder.clone())));
            return Ok(pack);
        }
    }
    if name == BASICS.manifest.name {
        return Ok(BASICS.clone());
    }
    Err(format!("There is no pack '{name}' here. Add it with: anycreate pack add <where it is>. To import a file of the film, start its name with ./"))
}

/// Every function that a film can use: the library, and the packs that the film can import.
#[derive(Debug, Clone, Default)]
pub struct Shelf {
    pub packs: Vec<Pack>,
    /// Packs that do not open, and why.
    pub broken: Vec<String>,
}

/// What a function is for, and its options.
pub struct Found<'a> {
    pub about: &'a str,
    pub options: Vec<(&'a str, &'a Opt)>,
    /// The pack that has it. Nothing for the library.
    pub pack: Option<&'a str>,
}

impl Shelf {
    /// The built-in pack and the packs beside a film.
    pub fn open(root: &Path) -> Self {
        let mut shelf = Self { packs: vec![], broken: vec![] };
        let mut folders = vec![root.join(FOLDER)];
        folders.extend(std::env::var_os(FOLDERS).iter().flat_map(std::env::split_paths));
        folders.extend(shelf_folder());
        let entries = folders.iter().flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten());
        let mut names: Vec<String> = entries.filter(|e| e.path().join("pack.json").is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        match origins(root) {
            Ok(list) => names.extend(list.into_iter().filter(|(_, o)| o.path.is_some()).map(|(n, _)| n)),
            Err(e) => shelf.broken.push(e),
        }
        names.push(BASICS.manifest.name.clone());
        names.sort();
        names.dedup();
        for name in names {
            match find(root, &name) {
                Ok(p) => shelf.packs.push(p),
                Err(e) => shelf.broken.push(e),
            }
        }
        shelf
    }

    /// A line of code that uses a function.
    pub fn snippet(&self, name: &str) -> Option<String> {
        let own = LIB
            .layers
            .get(name)
            .or_else(|| LIB.effects.get(name))
            .or_else(|| LIB.sound_effects.get(name))
            .map(|e| &e.snippet)
            .or_else(|| LIB.tools.get(name).map(|t| &t.snippet))
            .or((name == "film").then_some(&LIB.film.snippet));
        own.cloned().or_else(|| {
            self.packs.iter().find_map(|p| {
                let m = &p.manifest;
                m.parts
                    .get(name)
                    .or_else(|| m.effects.get(name))
                    .map(|i| i.snippet.clone())
                    .or_else(|| m.looks.get(name).map(|_| format!("adjustment({name}());")))
            })
        })
    }

    pub fn find(&self, name: &str) -> Option<Found<'_>> {
        if let (Some(about), options) = (LIB.about(name), LIB.options(name).unwrap_or_default()) {
            return Some(Found { about, options, pack: None });
        }
        self.packs.iter().find_map(|p| {
            let m = &p.manifest;
            let (about, options) = if let Some(i) = m.parts.get(name) {
                (i.about.as_str(), i.options.iter().chain(LIB.common.iter()).collect())
            } else if let Some(i) = m.effects.get(name) {
                (i.about.as_str(), i.options.iter().chain(LIB.hit.iter()).collect())
            } else {
                (m.looks.get(name)?.about.as_str(), LIB.hit.iter().collect())
            };
            Some(Found { about, options, pack: Some(&m.name) })
        })
    }
}

/// Small letters, digits and dashes.
pub fn is_pack_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.len() <= 60 && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn is_function_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase()) && name.chars().all(|c| c.is_ascii_alphanumeric())
}

/// A path that stays inside its folder.
pub fn is_inside(file: &str) -> bool {
    !file.is_empty() && !file.contains('\\') && Path::new(file).components().all(|c| matches!(c, Component::Normal(_)))
}
