//! `native-editor mcp serve`: lets an agent read the library, check a film and look at its frames.
//! One JSON message on each line. Nothing here writes a file or exports a film.

use anyhow::Result;
use base64::Engine;
use native_editor_core::{LIB, Setting, Shelf, load};
use native_editor_render::{Compositor, Gpu, export, sound};
use serde_json::{Map, Value, json};
use std::{
    io::{BufRead, Write},
    path::{Path, PathBuf},
    rc::Rc,
};

/// Newest first.
const VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const MOST_FRAMES: usize = 6;
const LONGEST_SIDE: u32 = 900;

/// What `tools/list` returns.
pub fn tools() -> Value {
    let film =
        json!({ "type": "string", "description": "The film script, for example film.js. It must be inside the folder that the server was started for." });
    let fill = json!({ "type": "object", "description": "Values for the inputs of a template.", "additionalProperties": true });
    let reads = json!({ "readOnlyHint": true, "destructiveHint": false, "idempotentHint": true, "openWorldHint": false });
    json!({ "tools": [
        { "name": "library", "title": "Film functions", "annotations": reads,
          "description": "Lists every layer, effect, look and pack that a film can use. With a name, returns its options, defaults and an example. Read it before you write a film.",
          "inputSchema": { "type": "object", "additionalProperties": false, "properties": { "name": { "type": "string", "description": "One function, for example grade or titleCard." } } } },
        { "name": "check_film", "title": "Check a film", "annotations": reads,
          "description": "Runs a film script. Returns its size, length, layers and markers, or the mistake with its line and its fix.",
          "inputSchema": { "type": "object", "additionalProperties": false, "required": ["film"], "properties": { "film": film, "inputs": fill } } },
        { "name": "look", "title": "Look at frames", "annotations": reads,
          "description": "Draws a film at up to 6 seconds and returns the pictures. Use it after each change, and look at the result before you say that it is done. It makes no file. To export, run: native-editor render.",
          "inputSchema": { "type": "object", "additionalProperties": false, "required": ["film", "at"], "properties": {
            "film": film, "inputs": fill,
            "at": { "type": "array", "description": "Film seconds, 1 to 6 of them.", "items": { "type": "number", "minimum": 0 }, "minItems": 1, "maxItems": MOST_FRAMES } } } }
    ] })
}

pub fn serve(root: &Path) -> Result<()> {
    let root = root.canonicalize()?;
    let mut renderer = None;
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        if let Some(answer) = handle(&root, &mut renderer, &line) {
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn handle(root: &Path, renderer: &mut Option<Compositor>, line: &str) -> Option<Value> {
    let error = |id: Value, code: i32, message: String| Some(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } }));
    let Ok(message) = serde_json::from_str::<Value>(line) else { return error(Value::Null, -32700, "This is not JSON".into()) };
    let id = message.get("id").cloned()?; // no id: a notification, which gets no answer
    let Some(method) = message["method"].as_str() else { return error(id, -32600, "The message has no method".into()) };
    let done = |result: Value| Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    match method {
        "initialize" => {
            let asked = message["params"]["protocolVersion"].as_str().unwrap_or("");
            let version = VERSIONS.iter().find(|v| **v == asked).unwrap_or(&VERSIONS[0]);
            done(
                json!({ "protocolVersion": version, "capabilities": { "tools": {} }, "serverInfo": { "name": "native-editor", "version": env!("CARGO_PKG_VERSION") } }),
            )
        }
        "ping" => done(json!({})),
        "tools/list" => done(tools()),
        "tools/call" => {
            let empty = Map::new();
            let args = message["params"]["arguments"].as_object().unwrap_or(&empty);
            let made = match message["params"]["name"].as_str() {
                Some("library") => library(root, args),
                Some("check_film") => film_facts(root, args),
                Some("look") => look(root, renderer, args),
                other => return error(id, -32602, format!("There is no tool {}", other.unwrap_or("without a name"))),
            };
            // A mistake of the caller is a result, so the model can read it and correct itself.
            done(match made {
                Ok((document, pictures)) => {
                    let mut content = vec![json!({ "type": "text", "text": serde_json::to_string_pretty(&document).unwrap_or_default() })];
                    content.extend(pictures.into_iter().map(|p| json!({ "type": "image", "data": p, "mimeType": "image/jpeg" })));
                    json!({ "content": content, "structuredContent": document, "isError": false })
                }
                Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
            })
        }
        other => error(id, -32601, format!("There is no method {other}")),
    }
}

type Answer = Result<(Value, Vec<String>), String>;

fn only(args: &Map<String, Value>, known: &[&str]) -> Result<(), String> {
    args.keys().find(|k| !known.contains(&k.as_str())).map_or(Ok(()), |k| Err(format!("There is no argument '{k}'. Use {}", known.join(", "))))
}

/// The film, when it is inside the folder of the server.
fn film(root: &Path, args: &Map<String, Value>) -> Result<(PathBuf, Setting), String> {
    let name = args.get("film").and_then(Value::as_str).ok_or("film is missing")?;
    let path = root.join(name).canonicalize().map_err(|e| format!("{name}: {e}"))?;
    if !path.starts_with(root) {
        return Err(format!("{name} is outside {}", root.display()));
    }
    let inputs = args.get("inputs").and_then(Value::as_object).cloned().unwrap_or_default();
    Ok((path, Setting { ears: Rc::new(sound::Listener), inputs }))
}

fn library(root: &Path, args: &Map<String, Value>) -> Answer {
    only(args, &["name"])?;
    let shelf = Shelf::open(root);
    let Some(name) = args.get("name").and_then(Value::as_str) else {
        let list = |rows: Vec<(&str, &str)>| rows.into_iter().map(|(n, a)| (n.to_string(), Value::from(a))).collect::<Map<_, _>>();
        let packs: Map<_, _> = shelf
            .packs
            .iter()
            .map(|p| {
                let m = &p.manifest;
                let looks = m.looks.iter().map(|(n, l)| (n, l.about.as_str()));
                (m.name.clone(), Value::Object(list(m.parts.iter().chain(m.effects.iter()).map(|(n, i)| (n, i.about.as_str())).chain(looks).collect())))
            })
            .collect();
        return Ok((
            json!({
                "layers": list(LIB.layers.iter().map(|(n, e)| (n, e.about.as_str())).collect()),
                "effects": list(LIB.effects.iter().map(|(n, e)| (n, e.about.as_str())).collect()),
                "sound_effects": list(LIB.sound_effects.iter().map(|(n, e)| (n, e.about.as_str())).collect()),
                "looks": list(LIB.looks.iter().map(|(n, e)| (n, e.about.as_str())).collect()),
                "tools": list(LIB.tools.iter().map(|(n, e)| (n, e.about.as_str())).collect()),
                "packs": packs,
            }),
            vec![],
        ));
    };
    let f = shelf.find(name).ok_or_else(|| format!("There is no '{name}'. Call library without a name to see the list"))?;
    let options: Map<_, _> = f.options.iter().map(|(n, o)| (n.to_string(), serde_json::to_value(o).unwrap_or_default())).collect();
    Ok((
        json!({ "name": name, "about": f.about, "pack": f.pack, "import": f.pack.map(|p| format!("import {{ {name} }} from '{p}';")), "example": shelf.snippet(name), "options": options }),
        vec![],
    ))
}

fn film_facts(root: &Path, args: &Map<String, Value>) -> Answer {
    only(args, &["film", "inputs"])?;
    let (path, setting) = film(root, args)?;
    let f = load(&path, setting).map_err(|e| e.to_string())?.film;
    let layers: Vec<_> = f
        .walk()
        .iter()
        .map(|(depth, l)| json!({ "name": l.name, "kind": l.kind.name(), "part": l.part, "at": l.at, "to": l.to, "line": l.line, "depth": depth }))
        .collect();
    let sounds: Vec<_> = f.audio.iter().map(|a| json!({ "name": a.name, "file": a.source, "at": a.at, "to": a.to, "line": a.line })).collect();
    Ok((json!({ "size": f.size, "fps": f.fps, "duration": f.duration, "layers": layers, "sounds": sounds, "markers": f.markers, "inputs": f.inputs }), vec![]))
}

fn look(root: &Path, renderer: &mut Option<Compositor>, args: &Map<String, Value>) -> Answer {
    only(args, &["film", "inputs", "at"])?;
    let (path, setting) = film(root, args)?;
    let at: Vec<f64> = args.get("at").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_f64).collect();
    if at.is_empty() || at.len() > MOST_FRAMES {
        return Err(format!("at needs 1 to {MOST_FRAMES} film seconds"));
    }
    let f = load(&path, setting).map_err(|e| e.to_string())?.film;
    if renderer.is_none() {
        *renderer = Some(Compositor::new(Gpu::headless().map_err(|e| format!("{e:#}"))?));
    }
    let r = renderer.as_mut().ok_or("The GPU did not open")?;
    r.set_root(path.parent().unwrap_or(root));
    r.media.forget(); // a clip can change between two calls
    let k = (LONGEST_SIDE as f64 / f.size[0].max(f.size[1]) as f64).min(1.0);
    let size = f.size.map(|v| ((v as f64 * k / 2.0).round() as u32 * 2).max(2));
    let target = export::screen(r, size);
    let (mut frames, mut pictures) = (vec![], vec![]);
    for second in at {
        let problems = r.draw_to(&f, f.frame_at(second), &target);
        let rgba = export::read(r, &target).map_err(|e| format!("{e:#}"))?;
        let rgb: Vec<u8> = rgba.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut jpeg = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode(&rgb, size[0], size[1], image::ExtendedColorType::Rgb8)
            .map_err(|e| e.to_string())?;
        pictures.push(base64::engine::general_purpose::STANDARD.encode(jpeg));
        frames.push(json!({ "at": second, "size": size, "problems": problems }));
    }
    Ok((json!({ "frames": frames }), pictures))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(root: &Path, method: &str, params: Value) -> Value {
        handle(root, &mut None, &json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string()).unwrap()
    }
    fn call(root: &Path, name: &str, args: Value) -> Value {
        ask(root, "tools/call", json!({ "name": name, "arguments": args }))["result"].clone()
    }

    #[test]
    fn it_speaks_the_protocol() {
        let root = Path::new(".");
        assert_eq!(ask(root, "initialize", json!({ "protocolVersion": "2025-03-26" }))["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(ask(root, "initialize", json!({ "protocolVersion": "1999-01-01" }))["result"]["protocolVersion"], VERSIONS[0]);
        assert_eq!(ask(root, "tools/list", json!({}))["result"]["tools"].as_array().unwrap().len(), 3);
        assert_eq!(ask(root, "nothing", json!({}))["error"]["code"], -32601);
        assert_eq!(handle(root, &mut None, "{").unwrap()["error"]["code"], -32700);
        assert!(handle(root, &mut None, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).is_none());
    }

    #[test]
    fn an_agent_can_read_check_and_look() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::write(root.join("film.js"), "import { titleCard } from 'basics';\nfilm({ duration: 2 });\ntitleCard('Hello');").unwrap();
        std::fs::write(root.join("bad.js"), "solid({ colour: 1 });").unwrap();
        assert_eq!(call(&root, "library", json!({ "name": "titleCard" }))["structuredContent"]["pack"], "basics");
        assert_eq!(call(&root, "check_film", json!({ "film": "film.js" }))["structuredContent"]["layers"][0]["part"], "basics/titleCard");
        let bad = call(&root, "check_film", json!({ "film": "bad.js" }));
        assert!(bad["isError"] == true && bad["content"][0]["text"].as_str().unwrap().contains("Did you mean 'color'"));
        let seen = call(&root, "look", json!({ "film": "film.js", "at": [0.5, 1.5] }));
        assert_eq!(seen["content"].as_array().unwrap().iter().filter(|c| c["type"] == "image").count(), 2);
        for (args, words) in [
            (json!({ "film": "../../etc/hosts" }), ""),
            (json!({ "film": "/etc/hosts" }), "outside"),
            (json!({ "film": "film.js", "path": 1 }), "There is no argument 'path'"),
            (json!({}), "film is missing"),
        ] {
            let r = call(&root, "check_film", args.clone());
            assert!(r["isError"] == true && r["content"][0]["text"].as_str().unwrap().contains(words), "{args} {r}");
        }
    }
}
