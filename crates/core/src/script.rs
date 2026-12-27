//! Runs a film script and returns the film.

use crate::{Film, Kind, Layer, packs};
use rquickjs::{
    CatchResultExt, CaughtError, Context, Ctx, Function, Module, Runtime,
    loader::{ImportAttributes, Loader, Resolver},
    module::Declared,
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const PRELUDE: &str = include_str!("prelude.js");
const TIME_LIMIT: Duration = Duration::from_secs(5);
const MEMORY_LIMIT: usize = 1 << 30;

/// Why a script did not make a film.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}{message}", self.place())]
pub struct ScriptError {
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

impl ScriptError {
    fn plain(message: impl Into<String>) -> Self {
        Self { message: message.into(), file: None, line: None }
    }

    /// `film.js line 12: `, or nothing when the line is unknown.
    pub fn place(&self) -> String {
        match (&self.file, self.line) {
            (Some(file), Some(line)) => format!("{file} line {line}: "),
            (None, Some(line)) => format!("Line {line}: "),
            (Some(file), None) => format!("{file}: "),
            (None, None) => String::new(),
        }
    }
}

/// A film, and every file that the script read. A change in one of them changes the film.
#[derive(Debug)]
pub struct Loaded {
    pub film: Film,
    pub files: Vec<PathBuf>,
}

/// Listens to a sound file for a script, so the picture can follow the music.
pub trait Ears {
    /// JSON with `rate`, `levels` (`all`, `low`, `mid`, `high`, each 0 to 1) and `hits` (second and strength).
    fn hear(&self, file: &Path) -> Result<Arc<String>, String>;
}

/// No ears. A script that listens to a sound gets an error.
pub struct Deaf;

impl Ears for Deaf {
    fn hear(&self, _: &Path) -> Result<Arc<String>, String> {
        Err("Nothing listens to sounds here".into())
    }
}

/// What a script gets from outside: ears for its sounds, and values for its inputs.
pub struct Setting {
    pub ears: Rc<dyn Ears>,
    pub inputs: serde_json::Map<String, serde_json::Value>,
}

impl<E: Ears + 'static> From<Rc<E>> for Setting {
    fn from(ears: Rc<E>) -> Self {
        Self { ears, inputs: Default::default() }
    }
}

/// Reads a film script from disk and runs it.
pub fn load(path: &Path, setting: impl Into<Setting>) -> Result<Loaded, ScriptError> {
    let source = std::fs::read_to_string(path).map_err(|e| ScriptError::plain(format!("Cannot read {}: {e}", path.display())))?;
    run_with(&source, path, setting)
}

/// Runs a script that does not listen to sounds.
pub fn run(source: &str, path: &Path) -> Result<Loaded, ScriptError> {
    run_with(source, path, Rc::new(Deaf))
}

/// Runs a script that is still in memory. `path` tells where its files are.
pub fn run_with(source: &str, path: &Path, setting: impl Into<Setting>) -> Result<Loaded, ScriptError> {
    let Setting { ears, inputs } = setting.into();
    let name = path.file_name().map_or("film.js".into(), |n| n.to_string_lossy().into_owned());
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf();
    let files = Rc::new(RefCell::new(vec![]));

    let runtime = Runtime::new().map_err(|e| ScriptError::plain(e.to_string()))?;
    runtime.set_memory_limit(MEMORY_LIMIT);
    runtime.set_max_stack_size(1 << 20);
    let started = Instant::now();
    let listening = Rc::new(Cell::new(Duration::ZERO)); // reading a long song is not the fault of the script
    let spent = listening.clone();
    runtime.set_interrupt_handler(Some(Box::new(move || started.elapsed().saturating_sub(spent.get()) > TIME_LIMIT)));
    runtime.set_loader(Beside, Files { folder: folder.clone(), files: files.clone() });
    let context = Context::full(&runtime).map_err(|e| ScriptError::plain(e.to_string()))?;

    let json = context.with(|ctx| -> Result<String, ScriptError> {
        let fail = |e: CaughtError| explain(e, &name, started.elapsed().saturating_sub(listening.get()));
        let globals = ctx.globals();
        let read = {
            let (folder, files) = (folder.clone(), files.clone());
            move |ctx: Ctx<'_>, file: String| -> rquickjs::Result<String> {
                let full = folder.join(&file);
                match std::fs::read_to_string(&full) {
                    Ok(text) => {
                        files.borrow_mut().push(full);
                        Ok(text)
                    }
                    Err(e) => Err(rquickjs::Exception::throw_message(&ctx, &e.to_string())),
                }
            }
        };
        let hear = {
            let (folder, listening) = (folder.clone(), listening.clone());
            move |file: String| -> String {
                let begun = Instant::now();
                let heard = ears.hear(&folder.join(file)).map_or_else(|e| serde_json::json!({ "error": e }).to_string(), |h| h.to_string());
                listening.set(listening.get() + begun.elapsed());
                heard
            }
        };
        let pack = {
            let folder = folder.clone();
            move |name: String| packs::find(&folder, &name).and_then(|p| p.for_script()).unwrap_or_else(|e| serde_json::json!({ "error": e }).to_string())
        };
        globals.set("__film", name.as_str()).catch(&ctx).map_err(fail)?;
        globals.set("__pack", Function::new(ctx.clone(), pack)).catch(&ctx).map_err(fail)?;
        globals.set("__inputs", serde_json::Value::Object(inputs).to_string()).catch(&ctx).map_err(fail)?;
        globals.set("__hear", Function::new(ctx.clone(), hear)).catch(&ctx).map_err(fail)?;
        globals.set("__library", crate::LIBRARY).catch(&ctx).map_err(fail)?;
        globals.set("__read", Function::new(ctx.clone(), read)).catch(&ctx).map_err(fail)?;
        let mut options = rquickjs::context::EvalOptions::default();
        options.filename = Some("native-editor:prelude".into());
        ctx.eval_with_options::<(), _>(PRELUDE, options).catch(&ctx).map_err(fail)?;

        let done = Module::evaluate(ctx.clone(), name.as_str(), source).catch(&ctx).map_err(fail)?;
        done.finish::<()>().catch(&ctx).map_err(fail)?;
        let finish: Function = globals.get("__finish").catch(&ctx).map_err(fail)?;
        finish.call::<_, String>(()).catch(&ctx).map_err(fail)
    })?;
    let mut film: Film = serde_json::from_str(&json).map_err(|e| ScriptError::plain(format!("The script made data that the renderer cannot read: {e}")))?;
    forget_name(&mut film.layers, &name);
    point_at_calls(&mut film);
    film.audio.iter_mut().for_each(|a| drop(a.file.take_if(|f| *f == name)));
    let files = files.borrow().clone();
    Ok(Loaded { film, files })
}

/// A line without a file is a line of the film itself.
fn forget_name(layers: &mut [Layer], name: &str) {
    for layer in layers {
        layer.file.take_if(|f| f == name);
        if let Kind::Group { layers } = &mut layer.kind {
            forget_name(layers, name);
        }
    }
}

/// A file, when it is not the film, and a line.
type Spot = (Option<String>, Option<u32>);
type See<'a> = dyn FnMut(&mut Option<u32>, &mut Option<String>, Option<u32>) + 'a;

/// When many layers come from one line of a helper, each one points at the line that called the helper.
fn point_at_calls(film: &mut Film) {
    fn walk(layers: &mut [Layer], see: &mut See) {
        for l in layers {
            see(&mut l.line, &mut l.file, l.called);
            if let Kind::Group { layers } = &mut l.kind {
                walk(layers, see);
            }
        }
    }
    let mut calls: HashMap<Spot, HashSet<Option<u32>>> = HashMap::new();
    let mut note = |line: &mut Option<u32>, file: &mut Option<String>, called: Option<u32>| {
        calls.entry((file.clone(), *line)).or_default().insert(called);
    };
    walk(&mut film.layers, &mut note);
    film.audio.iter_mut().for_each(|a| note(&mut a.line, &mut a.file, a.called));
    let mut point = |line: &mut Option<u32>, file: &mut Option<String>, called: Option<u32>| {
        if called.is_some() && calls.get(&(file.clone(), *line)).is_some_and(|c| c.len() > 1) {
            (*line, *file) = (called, None);
        }
    };
    walk(&mut film.layers, &mut point);
    film.audio.iter_mut().for_each(|a| point(&mut a.line, &mut a.file, a.called));
}

fn explain(error: CaughtError, film: &str, spent: Duration) -> ScriptError {
    if spent > TIME_LIMIT {
        return ScriptError::plain(format!("The script ran for more than {} seconds. Look for a loop that never ends.", TIME_LIMIT.as_secs()));
    }
    let known = |file: Option<String>| file.filter(|f| f != film && f != "native-editor:prelude");
    match error {
        CaughtError::Exception(e) => {
            let message = e.message().unwrap_or_else(|| "The script failed.".into());
            // The language itself knows the line. For other errors, the stack does.
            if let Ok(spot) = e.get::<_, rquickjs::Object>("film") {
                return ScriptError { message, file: known(spot.get("file").ok()), line: spot.get("line").ok() };
            }
            let (file, line) = e.stack().as_deref().and_then(first_place).map_or((None, None), |(f, l)| (Some(f), Some(l)));
            ScriptError { message, file: known(file), line }
        }
        CaughtError::Value(v) => ScriptError::plain(format!(
            "The script stopped with {}.",
            v.as_string().and_then(|s| s.to_string().ok()).unwrap_or_else(|| "a value that is not an error".into())
        )),
        CaughtError::Error(e) => ScriptError::plain(upper(&e.to_string())),
    }
}

fn upper(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}

/// The first line of a stack that is in a script, not in the prelude: `at play (film.js:12:3)`.
fn first_place(stack: &str) -> Option<(String, u32)> {
    stack.lines().find_map(|row| {
        let row = row.trim().trim_start_matches("at ").trim_end_matches(')');
        let row = row.rsplit_once('(').map_or(row, |(_, place)| place);
        let mut parts = row.rsplitn(3, ':');
        let (last, middle, file) = (parts.next()?, parts.next()?, parts.next());
        let (file, line) = match file {
            Some(file) => (file, middle.parse().ok()?),
            None => (middle, last.parse().ok()?),
        };
        (!file.starts_with("native-editor:")).then(|| (file.to_string(), line))
    })
}

/// Finds an imported file beside the file that imports it.
struct Beside;

impl Resolver for Beside {
    fn resolve<'js>(&mut self, _: &Ctx<'js>, base: &str, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<String> {
        let fail = |why: &str| Err(rquickjs::Error::new_resolving_message(base, name, why));
        // The module that lists the exports of a pack names its files in full.
        if name.starts_with("pack:") {
            return if base.starts_with("pack:") { Ok(name.into()) } else { fail("Import a pack by its name, for example 'basics'") };
        }
        if packs::is_pack_name(name) {
            return Ok(format!("pack:{name}"));
        }
        if !name.starts_with('.') {
            return fail("Start the name with ./ to import a file of the film, or use the name of a pack");
        }
        let mut path = PathBuf::new();
        for part in Path::new(base).parent().unwrap_or(Path::new("")).join(name).components() {
            match part {
                Component::CurDir => {}
                Component::ParentDir if path.file_name().is_some() => {
                    path.pop();
                }
                other => path.push(other),
            }
        }
        let path = path.to_string_lossy().into_owned();
        // A file of a pack can only import files of the same pack.
        match base.strip_prefix("pack:").and_then(|b| b.split('/').next()) {
            Some(pack) if !path.starts_with(&format!("pack:{pack}/")) => fail("A pack can only import its own files"),
            _ => Ok(path),
        }
    }
}

struct Files {
    folder: PathBuf,
    files: Rc<RefCell<Vec<PathBuf>>>,
}

impl Files {
    fn source(&mut self, name: &str) -> Result<String, String> {
        let Some(rest) = name.strip_prefix("pack:") else {
            let path = self.folder.join(name);
            let source = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
            self.files.borrow_mut().push(path);
            return Ok(source);
        };
        let (pack, file) = rest.split_once('/').map_or((rest, None), |(p, f)| (p, Some(f)));
        let pack = packs::find(&self.folder, pack)?;
        // A change in a pack changes the film too.
        if let Some(folder) = pack.folder() {
            self.files.borrow_mut().push(folder.join(file.unwrap_or("pack.json")));
        }
        match file {
            Some(file) => pack.read(file).map(|t| t.into_owned()),
            None => Ok(pack.module()),
        }
    }
}

impl Loader for Files {
    fn load<'js>(&mut self, ctx: &Ctx<'js>, name: &str, _: Option<ImportAttributes<'js>>) -> rquickjs::Result<Module<'js, Declared>> {
        let source = self.source(name).map_err(|e| rquickjs::Error::new_loading_message(name, e))?;
        Module::declare(ctx.clone(), name, source)
    }
}
