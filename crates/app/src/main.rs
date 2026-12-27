use anycreate::{App, bootstrap, mcp, packs, self_update, tools};
use anycreate_core::{Film, LIB, Layer, Loaded, Setting, Shelf};
use anycreate_render::{Compositor, Gpu, export, media, sound};
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use eframe::egui;
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

const TEMPLATE: &str = include_str!("../templates/film.js");

/// A code-first film editor. Write a film as a short script and see every change at once.
#[derive(Parser)]
#[command(
    name = "anycreate",
    version,
    args_conflicts_with_subcommands = true,
    after_help = "Examples:\n  anycreate init          write a first film\n  anycreate               open film.js from this folder\n  anycreate render film.js -o out.mp4"
)]
struct Cli {
    /// The film to open. film.js in this folder by default
    file: Option<PathBuf>,
    /// Print people-friendly text or one JSON document
    #[arg(long, global = true, value_enum, default_value = "human")]
    format: Format,
    #[command(subcommand)]
    verb: Option<Verb>,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Human,
    Json,
}

#[derive(Subcommand)]
enum Verb {
    /// Open a film in the editor
    Open {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// Start at this film second
        #[arg(long, default_value_t = 0.0)]
        at: f64,
    },
    /// Write a first film, or start from a template of a pack
    Init {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// A template: `reel`, or `pack/template`. See them with --list
        #[arg(long, short)]
        template: Option<String>,
        /// List the templates that this folder can use
        #[arg(long)]
        list: bool,
        /// Replace a film that is already there
        #[arg(long)]
        force: bool,
    },
    /// Run a film script and list its layers, and what is wrong with it
    Check {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// Fill in an input of a template: --set title="Summer"
        #[arg(long = "set", value_name = "NAME=VALUE", value_parser = pair)]
        set: Vec<(String, String)>,
    },
    /// Save single frames as PNG
    Frame {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// Film seconds. Repeat it for more frames
        #[arg(long, required = true, value_delimiter = ',')]
        at: Vec<f64>,
        /// The file to write. With more than one frame, the second goes into the name
        #[arg(short, long, default_value = "frame.png")]
        out: PathBuf,
        /// Fill in an input of a template: --set title="Summer"
        #[arg(long = "set", value_name = "NAME=VALUE", value_parser = pair)]
        set: Vec<(String, String)>,
    },
    /// Export the film as MP4, with sound, and check the result
    Render {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// exports/<name>.mp4 beside the film by default. With --data, {name} takes a value of the row
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// Fill in an input of a template: --set title="Summer"
        #[arg(long = "set", value_name = "NAME=VALUE", value_parser = pair)]
        set: Vec<(String, String)>,
        /// Make one film for each row of a JSON list: [{ "title": "One" }, { "title": "Two" }]
        #[arg(long, value_name = "FILE")]
        data: Option<PathBuf>,
    },
    /// Save the sound of the film as WAV, with every sound in its own file if you ask
    Sound {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        #[arg(short, long, default_value = "sound.wav")]
        out: PathBuf,
        /// Also save each sound on its own. Together they are the mix
        #[arg(long)]
        tracks: bool,
    },
    /// Listen to a file: its loudness, and the seconds where something starts
    Listen {
        input: PathBuf,
        /// Leave out weaker starts, 0 to 1
        #[arg(long, default_value_t = 0.3)]
        strength: f32,
    },
    /// List every layer, effect and look with its options and defaults
    Library {
        /// Show one entry, for example grade
        name: Option<String>,
    },
    /// Make, check, link and share packs of parts, effects, looks and templates
    #[command(subcommand)]
    Pack(PackVerb),
    /// Slow a clip down with new frames between the real ones (macOS)
    Slow {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(2..=16))]
        factor: u32,
    },
    /// Add motion blur that follows the movement (macOS)
    MotionBlur {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=100))]
        strength: u32,
    },
    /// Make a mask video of the people in a clip (macOS)
    Cutout {
        input: PathBuf,
        output: PathBuf,
        #[arg(long, value_enum, default_value = "all")]
        who: tools::Who,
    },
    /// Check that this computer has what the editor needs
    Doctor,
    /// Teach the AI tools on this computer to use the editor: installs its skills and its MCP server
    Bootstrap {
        /// Replace a skill with the same name
        #[arg(long)]
        force: bool,
        /// Show what would run
        #[arg(long)]
        dry_run: bool,
    },
    /// Let an agent check and look at films over MCP
    #[command(subcommand)]
    Mcp(McpVerb),
    /// Print completions for a shell
    Completions { shell: clap_complete::Shell },
    /// Replace this program with the latest release
    Update,
    /// Print the version
    Version,
}

#[derive(Subcommand)]
enum PackVerb {
    /// Write a new pack that works, for you to change
    New {
        folder: PathBuf,
        /// The name that films import. The name of the folder by default
        #[arg(long)]
        name: Option<String>,
    },
    /// Draw everything in a pack, tall and wide, and say what does not work
    Check {
        #[arg(default_value = ".")]
        folder: PathBuf,
        /// Also save a picture of every part, effect, look and template here
        #[arg(long)]
        pictures: Option<PathBuf>,
    },
    /// Use a pack from its own folder. A change in the pack shows in the film at once
    Link {
        folder: PathBuf,
        /// The folder of the film
        #[arg(long, default_value = ".")]
        film: PathBuf,
    },
    /// Copy a pack into the film: a folder, owner/repo, owner/repo/folder@tag, or a Git address
    Add {
        source: String,
        #[arg(long, default_value = ".")]
        film: PathBuf,
        /// Put it on the shelf, for every film on this computer
        #[arg(long)]
        shelf: bool,
        /// Replace the copy that is there
        #[arg(long)]
        force: bool,
    },
    /// List the packs that a film can use, and where they live
    List {
        #[arg(long, default_value = ".")]
        film: PathBuf,
    },
    /// Take a pack out of a film
    Remove {
        name: String,
        #[arg(long, default_value = ".")]
        film: PathBuf,
    },
}

#[derive(Subcommand)]
enum McpVerb {
    /// Serve on standard input and output
    Serve {
        /// Only films inside this folder
        #[arg(long, default_value = ".")]
        root: PathBuf,
    },
    /// Print the tools as JSON
    Tools,
}

fn pair(text: &str) -> Result<(String, String), String> {
    text.split_once('=').map(|(k, v)| (k.trim().to_string(), v.to_string())).filter(|(k, _)| !k.is_empty()).ok_or_else(|| "write it as name=value".into())
}

type Inputs = serde_json::Map<String, serde_json::Value>;

fn inputs(set: Vec<(String, String)>) -> Inputs {
    set.into_iter().map(|(k, v)| (k, v.into())).collect()
}

fn setting(inputs: Inputs) -> Setting {
    Setting { ears: std::rc::Rc::new(sound::Listener), inputs }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let as_json = cli.format == Format::Json;
    let print = |v: serde_json::Value| -> Result<()> {
        println!("{}", serde_json::to_string_pretty(&v)?);
        Ok(())
    };
    let verb = cli.verb.unwrap_or(Verb::Open { file: cli.file.unwrap_or_else(|| "film.js".into()), at: 0.0 });
    match verb {
        Verb::Open { file, at } => open(&file, at)?,
        Verb::Init { list: true, file, .. } => {
            let shelf = Shelf::open(&root(&file));
            let all: Vec<_> =
                shelf.packs.iter().flat_map(|p| p.manifest.templates.iter().map(|(n, t)| (format!("{}/{n}", p.manifest.name), t.about.clone()))).collect();
            if as_json {
                print(json!({ "templates": all.iter().map(|(n, a)| json!({ "name": n, "about": a })).collect::<Vec<_>>() }))?;
            } else {
                all.iter().for_each(|(n, a)| println!("{n:<20} {a}"));
                eprintln!("Start from one with: anycreate init --template {}", all.first().map_or("basics/reel", |t| &t.0));
            }
        }
        Verb::Init { file, force, template, .. } => {
            if file.exists() && !force {
                bail!("{} is already there. Use --force to replace it", file.display());
            }
            let text = template.map_or(Ok(TEMPLATE.to_string()), |t| from_template(&root(&file), &t))?;
            if let Some(folder) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&file, text)?;
            if as_json {
                print(json!({ "file": file }))?;
            } else {
                println!("{}", file.display());
                eprintln!("Open it with: anycreate {}", file.display());
            }
        }
        Verb::Check { file, set } => return check(&file, inputs(set), as_json),
        Verb::Frame { file, at, out, set } => {
            let (film, mut renderer) = ready(&file, inputs(set))?;
            let mut made = vec![];
            for second in &at {
                let target = if at.len() == 1 {
                    out.clone()
                } else {
                    out.with_file_name(format!("{}-{second}.png", out.file_stem().unwrap_or_default().to_string_lossy()))
                };
                let problems = export::still(&mut renderer, &film, film.frame_at(*second), film.size, &target)?;
                problems.iter().for_each(|p| eprintln!("{p}"));
                if !as_json {
                    println!("{}", target.display());
                }
                made.push(json!({ "file": target, "at": second, "problems": problems }));
            }
            if as_json {
                print(json!({ "frames": made }))?;
            }
        }
        Verb::Render { file, out, set, data } => {
            let given = inputs(set);
            let rows: Vec<Inputs> = match &data {
                None => vec![given.clone()],
                Some(d) => {
                    let text = std::fs::read_to_string(d).with_context(|| format!("Cannot read {}", d.display()))?;
                    let list: Vec<Inputs> =
                        serde_json::from_str(&text).with_context(|| format!("{} must be a list of rows: [{{ \"title\": \"One\" }}]", d.display()))?;
                    list.into_iter().map(|row| given.clone().into_iter().chain(row).collect()).collect()
                }
            };
            let mut reports = vec![];
            let mut good = true;
            for (n, row) in rows.iter().enumerate() {
                let out = target(&file, out.as_deref(), row, n, data.is_some())?;
                let (film, mut renderer) = ready(&file, row.clone())?;
                let mut last = -1;
                let report = export::export(&mut renderer, &film, &root(&file), &out, |part| {
                    let now = (part * 10.0) as i32;
                    if now > last && !as_json && rows.len() == 1 {
                        last = now;
                        eprintln!("{}%", now * 10);
                    }
                    true
                })?
                .context("The export stopped")?;
                for w in report.warnings.iter().cloned().chain(report.problems.iter().map(ToString::to_string)) {
                    eprintln!("{w}");
                }
                good &= report.warnings.is_empty() && report.problems.is_empty();
                if !as_json {
                    let sound = report.loudness.zip(report.peak).map_or("no sound".into(), |(l, p)| format!("{l:.1} LUFS, peak {p:.1} dB"));
                    eprintln!("{} frames at {} in one second, {sound}, made in {:.1} s", report.frames, report.fps, report.took);
                    println!("{}", report.file.display());
                }
                reports.push(serde_json::to_value(&report)?);
            }
            if as_json {
                print(if data.is_some() { json!({ "films": reports }) } else { reports.remove(0) })?;
            }
            if !good {
                return Ok(ExitCode::FAILURE);
            }
        }
        Verb::Pack(verb) => return pack(verb, as_json),
        Verb::Bootstrap { force, dry_run } => {
            let report = bootstrap::bootstrap(force, dry_run)?;
            if as_json {
                print(serde_json::to_value(&report)?)?;
            } else {
                report.steps.iter().for_each(|s| {
                    println!(
                        "{} {}{}",
                        if s.ok { "ok  " } else { "FAIL" },
                        s.command,
                        if s.detail.is_empty() { String::new() } else { format!("  ({})", s.detail) }
                    )
                });
                if !report.anycontext {
                    println!("anycontext is not installed. The skills are in:");
                    report.skills.iter().for_each(|s| println!("  {}", s.source));
                    println!("Add this MCP server to your AI tool:\n{}", serde_json::to_string_pretty(&report.mcp_server)?);
                }
            }
            if report.steps.iter().any(|s| !s.ok) {
                return Ok(ExitCode::FAILURE);
            }
        }
        Verb::Mcp(McpVerb::Tools) => print(mcp::tools())?,
        Verb::Mcp(McpVerb::Serve { root }) => mcp::serve(&root)?,
        Verb::Completions { shell } => clap_complete::generate(shell, &mut <Cli as clap::CommandFactory>::command(), "anycreate", &mut std::io::stdout()),
        Verb::Update => {
            let current = env!("CARGO_PKG_VERSION");
            let (to, updated) = match self_update::self_update("urmzd/anycreate", current, "anycreate")? {
                self_update::UpdateResult::AlreadyUpToDate => (current.to_string(), false),
                self_update::UpdateResult::Updated { to, .. } => (to, true),
            };
            if as_json {
                print(json!({ "from": current, "to": to, "updated": updated }))?;
            } else {
                println!("{}", if updated { format!("Updated from {current} to {to}") } else { format!("{current} is the latest version") });
            }
        }
        Verb::Sound { file, out, tracks } => {
            let film = anycreate_core::load(&file, setting(Inputs::new()))?.film;
            let mix = sound::mix(&film, &root(&file))?.context("The film has no sound")?;
            sound::write_wav(&out, &mix.samples)?;
            let (loudness, peak) = sound::measure(&out, false)?;
            if peak >= -0.1 {
                eprintln!("The mix is too loud and clips. Lower a gain. An export of the film does not have this problem");
            }
            let mut files = vec![];
            for (i, p) in mix.parts.iter().enumerate().filter(|_| tracks) {
                let name: String = p.name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '-' }).collect();
                let target = out.with_file_name(format!("{}-{}-{name}.wav", out.file_stem().unwrap_or_default().to_string_lossy(), i + 1));
                // Every file starts at second 0 of the film, so the files line up in any program.
                let mut whole = vec![0.0; (p.at * sound::RATE as f64).round() as usize * 2];
                whole.extend_from_slice(&p.samples);
                whole.resize(mix.samples.len(), 0.0);
                sound::write_wav(&target, &whole)?;
                files.push(json!({ "name": p.name, "file": target, "at": p.at, "to": p.to }));
            }
            if as_json {
                print(json!({ "file": out, "loudness": loudness, "peak": peak, "tracks": files }))?;
            } else {
                eprintln!("{loudness:.1} LUFS, peak {peak:.1} dB");
                println!("{}", out.display());
                files.iter().for_each(|f| println!("{}", f["file"].as_str().unwrap_or("")));
            }
        }
        Verb::Listen { input, strength } => {
            let heard = sound::listen(&input)?;
            let (loudness, peak) = sound::measure(&input, false)?;
            let hits: Vec<_> = heard.hits.iter().filter(|h| h.1 >= strength).collect();
            if as_json {
                print(
                    json!({ "duration": heard.duration, "loudness": loudness, "peak": peak, "hits": hits.iter().map(|h| json!({ "at": h.0, "strength": h.1 })).collect::<Vec<_>>() }),
                )?;
            } else {
                println!("{:.2} s, {loudness:.1} LUFS, peak {peak:.1} dB, {} starts", heard.duration, hits.len());
                hits.iter().for_each(|h| println!("{:>8.3}  {:.2}", h.0, h.1));
            }
        }
        Verb::Library { name } => library(name.as_deref(), as_json)?,
        Verb::Slow { input, output, factor } => print(tools::slow(&input, &output, factor)?)?,
        Verb::MotionBlur { input, output, strength } => print(tools::motion_blur(&input, &output, strength)?)?,
        Verb::Cutout { input, output, who } => print(tools::cutout(&input, &output, who)?)?,
        Verb::Doctor => return doctor(as_json),
        Verb::Version if as_json => print(json!({ "name": "anycreate", "version": env!("CARGO_PKG_VERSION") }))?,
        Verb::Version => println!("anycreate v{}", env!("CARGO_PKG_VERSION")),
    }
    Ok(ExitCode::SUCCESS)
}

fn open(file: &Path, at: f64) -> Result<()> {
    if !file.exists() {
        bail!("There is no film at {}. Write a first one with: anycreate init", file.display());
    }
    let mut options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} - anycreate", file.file_name().unwrap_or_default().to_string_lossy()))
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(new) = &mut options.wgpu_options.wgpu_setup {
        new.instance_descriptor.flags = anycreate_render::gpu_flags();
    }
    let path = file.to_path_buf();
    eframe::run_native("anycreate", options, Box::new(move |cc| Ok(Box::new(App::new(cc, &path, at)?)))).map_err(|e| anyhow::anyhow!("{e}"))
}

fn root(file: &Path) -> PathBuf {
    file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf()
}

/// The film that a template starts from.
fn from_template(root: &Path, name: &str) -> Result<String> {
    let shelf = Shelf::open(root);
    let (pack, template) = name.split_once('/').map_or((None, name), |(p, t)| (Some(p), t));
    let found: Vec<_> =
        shelf.packs.iter().filter(|p| pack.is_none_or(|n| n == p.manifest.name)).filter_map(|p| p.manifest.templates.get(template).map(|t| (p, t))).collect();
    match found[..] {
        [(p, t)] => p.read(&t.file).map(|t| t.into_owned()).map_err(|e| anyhow::anyhow!(e)),
        [] => bail!("There is no template '{name}'. See them with: anycreate init --list"),
        _ => bail!("More than one pack has a template '{template}'. Name the pack: {}/{template}", found[0].0.manifest.name),
    }
}

/// Where a film goes. `{title}` in the name takes the value of that input.
fn target(file: &Path, out: Option<&Path>, row: &Inputs, n: usize, many: bool) -> Result<PathBuf> {
    let Some(out) = out else {
        let name = file.file_stem().unwrap_or_default().to_string_lossy();
        return Ok(root(file).join("exports").join(if many { format!("{name}-{}.mp4", n + 1) } else { format!("{name}.mp4") }));
    };
    let mut name = out.to_string_lossy().into_owned();
    for (k, v) in row {
        let text = v.as_str().map_or_else(|| v.to_string(), ToString::to_string);
        // A value can hold anything, so only its letters and digits go into a file name.
        let safe: String = text.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        name = name.replace(&format!("{{{k}}}"), safe.trim_matches('-'));
    }
    let name = name.replace("{n}", &(n + 1).to_string());
    if many && name == out.to_string_lossy() {
        bail!("Every row would write {name}. Put an input in the name, for example -o \"out/{{n}}.mp4\"");
    }
    Ok(name.into())
}

fn pack(verb: PackVerb, as_json: bool) -> Result<ExitCode> {
    let show = |v: serde_json::Value, text: String| -> Result<()> {
        if as_json {
            println!("{}", serde_json::to_string_pretty(&v)?)
        } else {
            println!("{text}")
        }
        Ok(())
    };
    match verb {
        PackVerb::New { folder, name } => {
            let p = packs::create(&folder, name)?;
            show(json!({ "name": p.manifest.name, "folder": folder }), format!("{}", folder.display()))?;
            if !as_json {
                eprintln!("Try it in a film: anycreate pack link {}\nCheck it: anycreate pack check {}", folder.display(), folder.display());
            }
        }
        PackVerb::Check { folder, pictures } => {
            let r = packs::check(&folder, pictures.as_deref())?;
            if as_json {
                let mut v = serde_json::to_value(&r)?;
                v["ok"] = r.ok().into();
                println!("{}", serde_json::to_string_pretty(&v)?);
            } else {
                println!("{} {}", r.name, r.version);
                for i in &r.items {
                    println!(
                        "{} {:<9} {}{}",
                        if i.problems.is_empty() { "ok  " } else { "FAIL" },
                        i.kind,
                        i.name,
                        i.problems.iter().map(|p| format!("\n       {p}")).collect::<String>()
                    );
                }
                r.warnings.iter().for_each(|w| println!("note {w}"));
            }
            return Ok(if r.ok() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        PackVerb::Link { folder, film } => {
            let p = packs::link(&film, &folder)?;
            show(
                json!({ "name": p.manifest.name, "folder": folder }),
                format!("import {{ {} }} from '{}';", p.exports().iter().map(|e| e.0).collect::<Vec<_>>().join(", "), p.manifest.name),
            )?;
        }
        PackVerb::Add { source, film, shelf, force } => {
            let (p, folder) = packs::add(&film, &source, shelf, force)?;
            show(
                json!({ "name": p.manifest.name, "version": p.manifest.version, "license": p.manifest.license, "folder": folder }),
                format!("import {{ {} }} from '{}';", p.exports().iter().map(|e| e.0).collect::<Vec<_>>().join(", "), p.manifest.name),
            )?;
            if !as_json {
                eprintln!("{} {} by {}, license {}, in {}", p.manifest.name, p.manifest.version, p.manifest.author, p.manifest.license, folder.display());
            }
        }
        PackVerb::List { film } => {
            let (list, broken) = packs::list(&film)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&json!({ "packs": list, "broken": broken }))?);
            } else {
                for p in list {
                    println!("{} {}  ({})  {}", p.name, p.version, p.lives, p.about);
                    for (kind, names) in [("parts", p.parts), ("effects", p.effects), ("looks", p.looks), ("templates", p.templates)] {
                        if !names.is_empty() {
                            println!("  {kind:<10} {}", names.join(", "));
                        }
                    }
                }
            }
            broken.iter().for_each(|b| eprintln!("{b}"));
            return Ok(if broken.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE });
        }
        PackVerb::Remove { name, film } => {
            packs::remove(&film, &name)?;
            show(json!({ "removed": name }), format!("Removed {name}"))?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn ready(file: &Path, inputs: Inputs) -> Result<(Film, Compositor)> {
    let Loaded { film, .. } = anycreate_core::load(file, setting(inputs))?;
    let mut renderer = Compositor::new(Gpu::headless()?);
    renderer.set_root(&root(file));
    Ok((film, renderer))
}

fn check(file: &Path, inputs: Inputs, as_json: bool) -> Result<ExitCode> {
    use anycreate_core::{Kind, Mask};
    let Loaded { film, files } = match anycreate_core::load(file, setting(inputs)) {
        Ok(l) => l,
        Err(e) if as_json => {
            println!("{}", serde_json::to_string_pretty(&json!({ "ok": false, "error": { "message": e.message, "file": e.file, "line": e.line } }))?);
            return Ok(ExitCode::FAILURE);
        }
        Err(e) => return Err(e.into()),
    };
    let mut problems = vec![];
    let mut look = |line: Option<u32>, source: &str, rate: Option<f64>, picture: bool| {
        let place = line.map_or(String::new(), |l| format!("Line {l}: "));
        match media::probe(&root(file).join(source), rate) {
            Err(e) => problems.push(format!("{place}{e:#}")),
            Ok(c) => {
                if picture && c.width == 0 {
                    problems.push(format!("{place}{source} has no picture"));
                }
                if !picture && !c.sound {
                    problems.push(format!("{place}{source} has no sound"));
                }
                if c.hdr {
                    problems.push(format!("{place}{source} is HDR. Its colours look flat here. Convert it to SDR first"));
                }
                if c.uneven {
                    problems.push(format!("{place}{source} has uneven frame times. Speed changes can be off. Convert it to a steady frame rate first"));
                }
            }
        }
    };
    for (_, l) in film.walk() {
        match &l.kind {
            Kind::Video { source, rate, .. } => look(l.line, source, *rate, true),
            Kind::Image { source, .. } => look(l.line, source, None, true),
            _ => {}
        }
        if let Some(Mask::Matte { matte, .. }) = &l.mask {
            look(l.line, matte, None, true);
        }
    }
    for a in film.audio.iter().filter(|a| a.on) {
        look(a.line, &a.source, None, false);
    }
    let sounds: Vec<_> = film.audio.iter().map(|a| json!({ "name": a.name, "file": a.source, "at": a.at, "to": a.to, "line": a.line, "on": a.on, "under": a.duck.as_ref().map(|d| &d.under), "effects": a.effects.iter().map(|e| &e.kind).collect::<Vec<_>>() })).collect();
    let layers: Vec<_> = film.walk().iter().map(|(depth, l)| json!({ "name": l.name, "kind": l.kind.name(), "at": l.at, "to": l.to, "line": l.line, "depth": depth, "on": l.on, "clip": clip(&film, l), "effects": l.effects.iter().map(|e| &e.kind).collect::<Vec<_>>() })).collect();
    if as_json {
        let out = json!({ "ok": problems.is_empty(), "size": film.size, "fps": film.fps, "duration": film.duration, "frames": film.frames(), "layers": layers, "markers": film.markers, "inputs": film.inputs, "sounds": sounds, "files": files, "problems": problems });
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("{}x{}, {} frames in one second, {} s, {} layers", film.size[0], film.size[1], film.fps, film.duration, layers.len());
        for (depth, l) in film.walk() {
            let effects = l.effects.iter().map(|e| e.kind.as_str()).collect::<Vec<_>>().join(", ");
            println!(
                "{:>5}  {:>7.2} to {:>6.2}  {:10} {}{}{}",
                l.line.unwrap_or(0),
                l.at,
                l.to,
                l.kind.name(),
                "  ".repeat(depth),
                l.name,
                if effects.is_empty() { String::new() } else { format!("  [{effects}]") }
            );
        }
        for a in &film.audio {
            println!("{:>5}  {:>7.2} to {:>6.2}  {:10} {}", a.line.unwrap_or(0), a.at, a.to, "sound", a.name);
        }
        problems.iter().for_each(|p| eprintln!("{p}"));
    }
    Ok(if problems.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// The file of a video layer, and the first and last second of the file that the film shows.
fn clip(film: &Film, layer: &Layer) -> Option<serde_json::Value> {
    use anycreate_core::Kind;
    let Kind::Video { source, time, .. } = &layer.kind else { return None };
    let shown = (film.frame_at(layer.at)..film.frame_at(layer.to).min(film.frames())).map(|f| time.number(f));
    let (from, to) = shown.fold((f32::MAX, f32::MIN), |(low, high), s| (low.min(s), high.max(s)));
    (from <= to).then(|| json!({ "file": source, "from": from, "to": to }))
}

fn library(name: Option<&str>, as_json: bool) -> Result<()> {
    let Some(name) = name else {
        if as_json {
            println!("{}", serde_json::to_string_pretty(&*LIB)?);
            return Ok(());
        }
        let group = |title: &str, rows: Vec<(&str, &str)>| {
            println!("{title}");
            rows.iter().for_each(|(n, about)| println!("  {n:<11} {about}"));
            println!();
        };
        group("Layers", LIB.layers.iter().map(|(n, l)| (n, l.about.as_str())).collect());
        group("Effects", LIB.effects.iter().map(|(n, e)| (n, e.about.as_str())).collect());
        group("Sound effects", LIB.sound_effects.iter().map(|(n, e)| (n, e.about.as_str())).collect());
        group("Looks", LIB.looks.iter().map(|(n, l)| (n, l.about.as_str())).collect());
        group("Time, sound and more", LIB.tools.iter().map(|(n, t)| (n, t.about.as_str())).collect());
        for p in Shelf::open(Path::new(".")).packs {
            let m = &p.manifest;
            let looks = m.looks.iter().map(|(n, l)| (n, l.about.as_str()));
            group(&format!("Pack: {}", m.name), m.parts.iter().chain(m.effects.iter()).map(|(n, i)| (n, i.about.as_str())).chain(looks).collect());
        }
        println!("Show one with its options: anycreate library grade");
        return Ok(());
    };
    let shelf = Shelf::open(Path::new("."));
    let found = shelf
        .find(name)
        .with_context(|| format!("There is no '{name}' in the library or in the packs here. List them with: anycreate library, and: anycreate pack list"))?;
    let (about, options, pack) = (found.about, found.options, found.pack);
    let snippet = shelf.snippet(name).unwrap_or_default();
    if as_json {
        let options: serde_json::Map<_, _> = options.iter().map(|(n, o)| Ok((n.to_string(), serde_json::to_value(o)?))).collect::<Result<_>>()?;
        println!("{}", serde_json::to_string_pretty(&json!({ "name": name, "pack": pack, "about": about, "snippet": snippet, "options": options }))?);
        return Ok(());
    }
    if let Some(p) = pack {
        println!("import {{ {name} }} from '{p}';\n");
    }
    println!("{about}\n\n  {}\n", snippet.replace('\n', "\n  "));
    for (n, o) in options {
        let default = if o.default.is_null() { String::new() } else { format!("  Default: {}", o.default) };
        println!("  {n:<11} {}{default}", o.about);
    }
    Ok(())
}

fn doctor(as_json: bool) -> Result<ExitCode> {
    let runs = |program: &str| {
        Command::new(program)
            .arg("-version")
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().next().unwrap_or("").to_string())
    };
    let gpu = Gpu::headless();
    let mut checks = vec![("gpu", gpu.is_ok(), gpu.err().map_or("The GPU opens".into(), |e| format!("{e:#}")), "Update the graphics driver", true)];
    for program in ["ffmpeg", "ffprobe"] {
        let found = runs(program);
        checks.push((program, found.is_some(), found.unwrap_or_else(|| format!("{program} is not installed")), "brew install ffmpeg", true));
    }
    if cfg!(target_os = "macos") {
        let swift = Command::new("xcrun").args(["--find", "swiftc"]).output().is_ok_and(|o| o.status.success());
        checks.push((
            "swift",
            swift,
            if swift { "slow, motion-blur and cutout can compile" } else { "slow, motion-blur and cutout need the Swift compiler" }.into(),
            "xcode-select --install",
            false,
        ));
    }
    if as_json {
        let list: Vec<_> = checks.iter().map(|(id, ok, detail, fix, required)| json!({ "id": id, "ok": ok, "detail": detail, "fix": if *ok { None } else { Some(fix) }, "required": required })).collect();
        println!("{}", serde_json::to_string_pretty(&json!({ "checks": list }))?);
    } else {
        for (id, ok, detail, fix, _) in &checks {
            println!("{} {id:<8} {detail}{}", if *ok { "ok  " } else { "FAIL" }, if *ok { String::new() } else { format!(". Fix: {fix}") });
        }
    }
    Ok(if checks.iter().all(|(_, ok, _, _, required)| *ok || !required) { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
