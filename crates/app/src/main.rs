use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, ValueEnum};
use eframe::egui;
use native_editor::{App, tools};
use native_editor_core::{Film, LIB, Loaded};
use native_editor_render::{Compositor, Gpu, export, media, sound};
use serde_json::json;
use std::{
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

const TEMPLATE: &str = include_str!("../../../templates/film.js");

/// A code-first film editor. Write a film as a short script and see every change at once.
#[derive(Parser)]
#[command(
    name = "native-editor",
    version,
    args_conflicts_with_subcommands = true,
    after_help = "Examples:\n  native-editor init          write a first film\n  native-editor               open film.js from this folder\n  native-editor render film.js -o out.mp4"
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
    /// Write a first film that runs without any footage
    Init {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// Replace a film that is already there
        #[arg(long)]
        force: bool,
    },
    /// Run a film script and list its layers, and what is wrong with it
    Check {
        #[arg(default_value = "film.js")]
        file: PathBuf,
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
    },
    /// Export the film as MP4, with sound, and check the result
    Render {
        #[arg(default_value = "film.js")]
        file: PathBuf,
        /// exports/<name>.mp4 beside the film by default
        #[arg(short, long)]
        out: Option<PathBuf>,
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
    /// Print the version
    Version,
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
        Verb::Init { file, force } => {
            if file.exists() && !force {
                bail!("{} is already there. Use --force to replace it", file.display());
            }
            if let Some(folder) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(folder)?;
            }
            std::fs::write(&file, TEMPLATE)?;
            if as_json {
                print(json!({ "file": file }))?;
            } else {
                println!("{}", file.display());
                eprintln!("Open it with: native-editor {}", file.display());
            }
        }
        Verb::Check { file } => return check(&file, as_json),
        Verb::Frame { file, at, out } => {
            let (film, mut renderer) = ready(&file)?;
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
        Verb::Render { file, out } => {
            let (film, mut renderer) = ready(&file)?;
            let out = out.unwrap_or_else(|| root(&file).join("exports").join(file.with_extension("mp4").file_name().unwrap_or_default()));
            let mut last = -1;
            let report = export::export(&mut renderer, &film, &root(&file), &out, |part| {
                let now = (part * 10.0) as i32;
                if now > last && !as_json {
                    last = now;
                    eprintln!("{}%", now * 10);
                }
                true
            })?
            .context("The export stopped")?;
            for w in report.warnings.iter().cloned().chain(report.problems.iter().map(ToString::to_string)) {
                eprintln!("{w}");
            }
            if as_json {
                print(serde_json::to_value(&report)?)?;
            } else {
                let sound = report.loudness.zip(report.peak).map_or("no sound".into(), |(l, p)| format!("{l:.1} LUFS, peak {p:.1} dB"));
                eprintln!("{} frames at {} in one second, {sound}, made in {:.1} s", report.frames, report.fps, report.took);
                println!("{}", report.file.display());
            }
            if !report.warnings.is_empty() || !report.problems.is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Verb::Sound { file, out, tracks } => {
            let film = native_editor_core::load(&file, std::rc::Rc::new(sound::Listener))?.film;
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
        Verb::Version if as_json => print(json!({ "name": "native-editor", "version": env!("CARGO_PKG_VERSION") }))?,
        Verb::Version => println!("native-editor v{}", env!("CARGO_PKG_VERSION")),
    }
    Ok(ExitCode::SUCCESS)
}

fn open(file: &Path, at: f64) -> Result<()> {
    if !file.exists() {
        bail!("There is no film at {}. Write a first one with: native-editor init", file.display());
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title(format!("{} - native-editor", file.file_name().unwrap_or_default().to_string_lossy()))
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([760.0, 480.0])
            .with_icon(egui::IconData::default()),
        ..Default::default()
    };
    let path = file.to_path_buf();
    eframe::run_native("native-editor", options, Box::new(move |cc| Ok(Box::new(App::new(cc, &path, at)?)))).map_err(|e| anyhow::anyhow!("{e}"))
}

fn root(file: &Path) -> PathBuf {
    file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).to_path_buf()
}

fn ready(file: &Path) -> Result<(Film, Compositor)> {
    let Loaded { film, .. } = native_editor_core::load(file, std::rc::Rc::new(sound::Listener))?;
    let mut renderer = Compositor::new(Gpu::headless()?);
    renderer.set_root(&root(file));
    Ok((film, renderer))
}

fn check(file: &Path, as_json: bool) -> Result<ExitCode> {
    use native_editor_core::{Kind, Mask};
    let Loaded { film, files } = match native_editor_core::load(file, std::rc::Rc::new(sound::Listener)) {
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
    let layers: Vec<_> = film.walk().iter().map(|(depth, l)| json!({ "name": l.name, "kind": l.kind.name(), "at": l.at, "to": l.to, "line": l.line, "depth": depth, "on": l.on, "effects": l.effects.iter().map(|e| &e.kind).collect::<Vec<_>>() })).collect();
    if as_json {
        let out = json!({ "ok": problems.is_empty(), "size": film.size, "fps": film.fps, "duration": film.duration, "frames": film.frames(), "layers": layers, "markers": film.markers, "sounds": sounds, "files": files, "problems": problems });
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
        println!("Show one with its options: native-editor library grade");
        return Ok(());
    };
    let (about, snippet) = LIB
        .layers
        .get(name)
        .or_else(|| LIB.effects.get(name))
        .or_else(|| LIB.sound_effects.get(name))
        .map(|e| (&e.about, &e.snippet))
        .or_else(|| LIB.tools.get(name).map(|t| (&t.about, &t.snippet)))
        .or((name == "film").then_some((&LIB.film.about, &LIB.film.snippet)))
        .with_context(|| format!("There is no '{name}' in the library. List it with: native-editor library"))?;
    let options = LIB.options(name).unwrap_or_default();
    if as_json {
        let options: serde_json::Map<_, _> = options.iter().map(|(n, o)| Ok((n.to_string(), serde_json::to_value(o)?))).collect::<Result<_>>()?;
        println!("{}", serde_json::to_string_pretty(&json!({ "name": name, "about": about, "snippet": snippet, "options": options }))?);
        return Ok(());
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
