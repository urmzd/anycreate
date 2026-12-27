//! Clips and stills. ffmpeg reads the clips, one process for each layer that plays.

use crate::gpu::{Gpu, Picture};
use anyhow::{Context, Result, anyhow, bail};
use serde::Serialize;
use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::mpsc::{Receiver, sync_channel},
};

/// Pictures that stay on the GPU, so scrubbing back and slow motion do not read the file again.
const CACHE_BYTES: usize = 640 << 20;
/// Read forward up to this many frames before a new seek pays off.
const READ_ON: i64 = 60;

/// What ffprobe says about a file.
#[derive(Debug, Clone, Serialize)]
pub struct Clip {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration: f64,
    pub frames: i64,
    pub sound: bool,
    /// The clip is brighter than a normal screen can show.
    pub hdr: bool,
    /// The frames of the clip are not evenly spaced in time.
    pub uneven: bool,
    #[serde(skip)]
    untagged: bool,
    /// Some parts of the picture are clear.
    #[serde(skip)]
    clear: bool,
    /// The number of the first picture, when the clip is a row of pictures.
    #[serde(skip)]
    first: Option<i64>,
}

/// Numbered pictures, such as `frames/%04d.jpg`: the first number, and how many follow without a gap.
fn numbered(path: &Path) -> Result<Option<(i64, i64)>> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let Some((before, rest)) = name.split_once('%') else { return Ok(None) };
    let Some((width, after)) = rest.split_once('d') else { return Ok(None) };
    let width: usize = width.trim_start_matches('0').parse().unwrap_or(0);
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut numbers: Vec<i64> = std::fs::read_dir(folder)
        .with_context(|| format!("There is no folder {}", folder.display()))?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let digits = name.strip_prefix(before)?.strip_suffix(after)?;
            (digits.len() >= width.max(1) && digits.bytes().all(|b| b.is_ascii_digit())).then(|| digits.parse().ok())?
        })
        .collect();
    numbers.sort_unstable();
    let Some(first) = numbers.first().copied() else { bail!("There are no pictures like {}", path.display()) };
    Ok(Some((first, numbers.iter().zip(first..).take_while(|(a, b)| **a == *b).count() as i64)))
}

/// Reads the size, speed and length of a file.
pub fn probe(path: &Path, rate: Option<f64>) -> Result<Clip> {
    let pictures = numbered(path)?;
    if pictures.is_none() && !path.exists() {
        bail!("There is no file {}", path.display());
    }
    let mut c = Command::new("ffprobe");
    c.args(["-v", "error", "-show_streams", "-show_format", "-of", "json"]);
    if let Some((first, _)) = pictures {
        c.args(["-framerate", &rate.unwrap_or(30.0).to_string(), "-start_number", &first.to_string()]);
    }
    let out = c.arg(path).output().context("ffprobe is not installed. Install ffmpeg")?;
    if !out.status.success() {
        bail!("ffmpeg cannot read {}: {}", path.display(), String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or(""));
    }
    let v: serde_json::Value = serde_json::from_slice(&out.stdout)?;
    let streams = v["streams"].as_array().cloned().unwrap_or_default();
    let sound = streams.iter().any(|s| s["codec_type"] == "audio");
    let length = |s: &serde_json::Value| s["duration"].as_str().and_then(|d| d.parse::<f64>().ok());
    let duration = length(&v["format"]).unwrap_or(0.0);
    let Some(s) = streams.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1) else {
        return Ok(Clip { width: 0, height: 0, fps: 0.0, duration, frames: 0, sound, hdr: false, uneven: false, untagged: false, clear: false, first: None });
    };
    let ratio = |k: &str| {
        s[k].as_str()
            .and_then(|t| t.split_once('/'))
            .and_then(|(a, b)| Some(a.parse::<f64>().ok()? / b.parse::<f64>().ok()?))
            .filter(|f| f.is_finite() && *f > 0.0)
    };
    let (average, exact) = (ratio("avg_frame_rate"), ratio("r_frame_rate"));
    let fps = pictures.map(|_| rate.unwrap_or(30.0)).or(average).or(exact).unwrap_or(30.0);
    let mut size = [s["width"].as_u64().unwrap_or(0) as u32, s["height"].as_u64().unwrap_or(0) as u32];
    let turned = s["side_data_list"].as_array().into_iter().flatten().find_map(|d| d["rotation"].as_f64()).unwrap_or(0.0);
    if (turned.abs() / 90.0).round() as i64 % 2 == 1 {
        size.reverse();
    }
    let duration = length(s).unwrap_or(duration);
    let transfer = s["color_transfer"].as_str().unwrap_or("");
    Ok(Clip {
        width: size[0],
        height: size[1],
        fps,
        duration,
        frames: pictures.map(|p| p.1).or_else(|| s["nb_frames"].as_str().and_then(|n| n.parse().ok())).unwrap_or((duration * fps).round() as i64).max(1),
        first: pictures.map(|p| p.0),
        sound,
        hdr: matches!(transfer, "arib-std-b67" | "smpte2084"),
        uneven: matches!((average, exact), (Some(a), Some(e)) if (a / e - 1.0).abs() > 0.01),
        clear: s["pix_fmt"].as_str().is_some_and(|f| {
            f.contains("rgba")
                || f.contains("bgra")
                || f.contains("argb")
                || f.contains("abgr")
                || f.contains("yuva")
                || f.contains("gbrap")
                || f.starts_with("ya")
        }),
        untagged: s["color_space"].as_str().is_none_or(|c| c == "unknown"),
    })
}

type Key = (PathBuf, [u32; 2], i64);

struct Reader {
    child: Child,
    frames: Receiver<Vec<u8>>,
    next: i64,
    used: u64,
}

impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct Media {
    gpu: Gpu,
    root: PathBuf,
    clips: HashMap<PathBuf, Result<Rc<Clip>, String>>,
    stills: HashMap<PathBuf, Result<Rc<Picture>, String>>,
    frames: HashMap<Key, (Rc<Picture>, u64)>,
    bytes: usize,
    readers: HashMap<(u64, PathBuf, [u32; 2]), Reader>,
    clock: u64,
}

impl Media {
    pub fn new(gpu: Gpu) -> Self {
        Self { gpu, root: PathBuf::new(), clips: HashMap::new(), stills: HashMap::new(), frames: HashMap::new(), bytes: 0, readers: HashMap::new(), clock: 0 }
    }

    /// The folder of the film. Every file name starts from it.
    pub fn set_root(&mut self, root: &Path) {
        if self.root != root {
            self.root = root.to_path_buf();
            self.forget();
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Drops what it knows, for example after a clip changed on disk.
    pub fn forget(&mut self) {
        self.clips.clear();
        self.stills.clear();
        self.frames.clear();
        self.readers.clear();
        self.bytes = 0;
    }

    /// Call once for each film frame. It stops readers that no layer used for a while.
    pub fn tick(&mut self) {
        self.clock += 1;
        let now = self.clock;
        self.readers.retain(|_, r| now - r.used < 20);
    }

    pub fn clip(&mut self, source: &str, rate: Option<f64>) -> Result<Rc<Clip>, String> {
        let path = self.root.join(source);
        self.clips.entry(path.clone()).or_insert_with(|| probe(&path, rate).map(Rc::new).map_err(|e| format!("{e:#}"))).clone()
    }

    pub fn still(&mut self, source: &str) -> Result<Rc<Picture>, String> {
        let path = self.root.join(source);
        let gpu = &self.gpu;
        self.stills.entry(path.clone()).or_insert_with(|| still(gpu, &path).map(Rc::new).map_err(|e| format!("{e:#}"))).clone()
    }

    /// The picture of a clip at a second of the clip. `slot` names the layer. `scale` is how large the clip needs to be.
    pub fn frame(&mut self, slot: u64, source: &str, rate: Option<f64>, seconds: f64, scale: f64) -> Result<Rc<Picture>, String> {
        let clip = self.clip(source, rate)?;
        if clip.width == 0 {
            return Err(format!("{source} has no picture"));
        }
        let path = self.root.join(source);
        let even = |v: u32| ((v as f64 * scale.min(1.0) / 2.0).round() as u32 * 2).max(2);
        let size = if scale >= 1.0 { [clip.width, clip.height] } else { [even(clip.width), even(clip.height)] };
        let wanted = ((seconds * clip.fps + 1e-3).floor() as i64).clamp(0, clip.frames - 1);
        // The last frames can be missing from a file, so step back until one is there.
        for n in [wanted, wanted - 1, wanted - 2, wanted - 5].into_iter().filter(|n| *n >= 0) {
            if let Some(found) = self.read(slot, &path, &clip, size, n).map_err(|e| format!("{e:#}"))? {
                return Ok(found);
            }
        }
        Err(format!("{source} has no picture at {seconds:.2} s"))
    }

    fn read(&mut self, slot: u64, path: &Path, clip: &Clip, size: [u32; 2], n: i64) -> Result<Option<Rc<Picture>>> {
        let now = self.clock;
        if let Some((picture, used)) = self.frames.get_mut(&(path.to_path_buf(), size, n)) {
            *used = now;
            if let Some(r) = self.readers.get_mut(&(slot, path.to_path_buf(), size)) {
                r.used = now;
            }
            return Ok(Some(picture.clone()));
        }
        let key = (slot, path.to_path_buf(), size);
        if !self.readers.get(&key).is_some_and(|r| n >= r.next && n - r.next <= READ_ON) {
            self.readers.insert(key.clone(), open(path, clip, size, n, now)?);
        }
        let reader = self.readers.get_mut(&key).expect("the reader was just opened");
        reader.used = now;
        loop {
            let Ok(bytes) = reader.frames.recv() else {
                self.readers.remove(&key);
                return Ok(None);
            };
            reader.next += 1;
            if reader.next > n {
                let picture = Rc::new(Picture::from_rgba(&self.gpu, size, &bytes));
                self.keep((path.to_path_buf(), size, n), picture.clone());
                return Ok(Some(picture));
            }
        }
    }

    fn keep(&mut self, key: Key, picture: Rc<Picture>) {
        self.bytes += picture.bytes();
        self.frames.insert(key, (picture, self.clock));
        while self.bytes > CACHE_BYTES && self.frames.len() > 1 {
            let Some(oldest) = self.frames.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| k.clone()) else { break };
            if let Some((gone, _)) = self.frames.remove(&oldest) {
                self.bytes -= gone.bytes();
            }
        }
    }
}

fn open(path: &Path, clip: &Clip, size: [u32; 2], first: i64, now: u64) -> Result<Reader> {
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-nostdin"]);
    if cfg!(target_os = "macos") && clip.height.max(clip.width) > 2000 && clip.first.is_none() {
        c.args(["-hwaccel", "videotoolbox"]);
    }
    if let Some(number) = clip.first {
        // A seek in a row of pictures can land one picture too early. The number is exact.
        c.args(["-framerate", &clip.fps.to_string(), "-start_number", &(number + first).to_string()]);
    } else if first > 0 {
        c.args(["-ss", &format!("{:.6}", (first as f64 - 0.5) / clip.fps)]);
    }
    // A clip that does not name its colours is BT.709 when it is large. ffmpeg would guess BT.601.
    let matrix = if clip.untagged && clip.height.max(clip.width) >= 1280 && clip.first.is_none() { ":in_color_matrix=bt709" } else { "" };
    c.arg("-i").arg(path);
    c.args([
        "-map",
        "0:v:0",
        "-an",
        "-sn",
        "-vf",
        &format!(
            "scale={}:{}:flags=bicubic{matrix}{}",
            size[0],
            size[1],
            if clip.clear { ",format=gbrap,premultiply=inplace=1,format=rgba" } else { ",format=rgba" }
        ),
    ]);
    c.args(["-fps_mode", "passthrough", "-f", "rawvideo", "pipe:1"]);
    let mut child = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().context("ffmpeg is not installed")?;
    let mut out = child.stdout.take().ok_or_else(|| anyhow!("ffmpeg has no output"))?;
    let (send, frames) = sync_channel(3);
    let length = size[0] as usize * size[1] as usize * 4;
    std::thread::spawn(move || {
        loop {
            let mut bytes = vec![0; length];
            if out.read_exact(&mut bytes).is_err() || send.send(bytes).is_err() {
                break;
            }
        }
    });
    Ok(Reader { child, frames, next: first, used: now })
}

fn still(gpu: &Gpu, path: &Path) -> Result<Picture> {
    use image::ImageDecoder;
    if !path.exists() {
        bail!("There is no file {}", path.display());
    }
    let mut decoder = image::ImageReader::open(path)?.with_guessed_format()?.into_decoder().with_context(|| format!("Cannot read {}", path.display()))?;
    let turn = decoder.orientation()?;
    let mut picture = image::DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(turn);
    let limit = gpu.device.limits().max_texture_dimension_2d;
    if picture.width().max(picture.height()) > limit {
        picture = picture.resize(limit, limit, image::imageops::FilterType::Triangle);
    }
    let mut rgba = picture.into_rgba8();
    for p in rgba.pixels_mut() {
        let a = p.0[3] as u32;
        if a < 255 {
            for v in &mut p.0[..3] {
                *v = ((*v as u32 * a + 127) / 255) as u8;
            }
        }
    }
    Ok(Picture::from_rgba(gpu, [rgba.width(), rgba.height()], &rgba))
}
