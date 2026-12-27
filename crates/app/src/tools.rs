//! Clip tools that use Apple's frameworks through small Swift programs. The first run compiles them.

use anyhow::{Context, Result, bail};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const FLOW: &str = include_str!("../../../helpers/flow.swift");
const PEOPLE: &str = include_str!("../../../helpers/people.swift");

/// Which people a cut-out keeps.
#[derive(Debug, Clone, Copy, clap::ValueEnum)]
pub enum Who {
    /// Everyone in the frame
    All,
    /// The person who fills most of the frame
    Largest,
}

/// New frames between the real ones. `factor` 4 plays four times slower.
pub fn slow(input: &Path, output: &Path, factor: u32) -> Result<serde_json::Value> {
    flow("slow", input, output, factor)
}

/// Motion blur that follows the movement in the clip.
pub fn motion_blur(input: &Path, output: &Path, strength: u32) -> Result<serde_json::Value> {
    flow("blur", input, output, strength)
}

fn flow(mode: &str, input: &Path, output: &Path, number: u32) -> Result<serde_json::Value> {
    exists(input)?;
    let out = Command::new(helper("flow", FLOW)?).arg(mode).arg(input).arg(output).arg(number.to_string()).output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}

/// A black and white video of the people in a clip, for `mask: { video: ... }`. White is a person.
pub fn cutout(input: &Path, output: &Path, who: Who) -> Result<serde_json::Value> {
    exists(input)?;
    let mut people = Command::new(helper("people", PEOPLE)?)
        .arg(input)
        .arg(if matches!(who, Who::All) { "all" } else { "largest" })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut notes = BufReader::new(people.stderr.take().context("the helper has no output")?);
    let mut first = String::new();
    notes.read_line(&mut first)?;
    let Ok(info) = serde_json::from_str::<serde_json::Value>(&first) else { bail!("{}", first.trim()) };
    let size = format!("{}x{}", info["width"], info["height"]);
    let pictures = people.stdout.take().context("the helper has no output")?;
    let made = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-nostdin",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "gray",
            "-video_size",
            &size,
            "-framerate",
            &info["fps"].to_string(),
            "-i",
            "pipe:0",
        ])
        .args([
            "-vf",
            "scale=in_range=pc:out_range=tv,crop=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "fast",
            "-crf",
            "12",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
        ])
        .arg(output)
        .stdin(pictures)
        .output()
        .context("ffmpeg is not installed")?;
    let mut rest = String::new();
    std::io::Read::read_to_string(&mut notes, &mut rest)?;
    if !people.wait()?.success() {
        bail!("{}", rest.trim());
    }
    if !made.status.success() {
        bail!("ffmpeg cannot write {}: {}", output.display(), String::from_utf8_lossy(&made.stderr).trim());
    }
    Ok(info)
}

fn exists(path: &Path) -> Result<()> {
    if !path.exists() {
        bail!("There is no file {}", path.display());
    }
    Ok(())
}

/// The compiled helper. It is made again when its source changes.
fn helper(name: &str, source: &str) -> Result<PathBuf> {
    if !cfg!(target_os = "macos") {
        bail!("This tool uses Apple's frameworks, so it needs a Mac");
    }
    let mut h = DefaultHasher::new();
    source.hash(&mut h);
    let folder = PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join("Library/Caches/native-editor/helpers");
    let program = folder.join(format!("{name}-{:016x}", h.finish()));
    if program.exists() {
        return Ok(program);
    }
    std::fs::create_dir_all(&folder)?;
    eprintln!("Compiling the {name} helper. This happens once.");
    let work = folder.join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&work)?;
    let file = work.join("main.swift");
    std::fs::write(&file, source)?;
    let built = work.join(name);
    let out = Command::new("xcrun")
        .args(["swiftc", "-O", "-swift-version", "5", "-o"])
        .arg(&built)
        .arg(&file)
        .output()
        .context("The Swift compiler is not installed. Run xcode-select --install")?;
    let done = if out.status.success() {
        std::fs::rename(&built, &program).map_err(Into::into)
    } else {
        Err(anyhow::anyhow!("The {name} helper does not compile: {}", String::from_utf8_lossy(&out.stderr).trim()))
    };
    std::fs::remove_dir_all(&work)?;
    done.map(|()| program)
}
