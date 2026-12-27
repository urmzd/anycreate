//! Sound. ffmpeg only decodes. The mix, the effects and the listening are here, so a change is heard at once.

use anyhow::{Context, Result, anyhow, bail};
use native_editor_core::{Audio, Duck, Effect, Film, Track};
use std::{
    collections::HashMap,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, LazyLock, Mutex},
    time::SystemTime,
};

pub const RATE: u32 = 48_000;
const HZ: f32 = RATE as f32;
/// Decoded sound that stays in memory.
const CACHE_BYTES: usize = 1 << 30;
/// Below this level a sound counts as silent, for ducking.
const SILENT: f32 = 0.006;

/// One `audio` of the film, with its effects, volume and dips already in it.
pub struct Part {
    pub name: String,
    pub line: Option<u32>,
    pub file: Option<String>,
    pub at: f64,
    /// Where the file ends, or where the script stops it.
    pub to: f64,
    /// Stereo, from `at`. An echo can go on after `to`.
    pub samples: Vec<f32>,
}

/// The whole sound of a film: stereo, 48 kHz, left and right in turn.
#[derive(Default)]
pub struct Sound {
    pub samples: Vec<f32>,
    /// The sounds that make the mix. Together they are the mix.
    pub parts: Vec<Part>,
}

/// The loudest value in each of `count` equal parts, for a waveform.
pub fn peaks(samples: &[f32], count: usize) -> Vec<f32> {
    let part = (samples.len() / count.max(1)).max(2);
    samples.chunks(part).take(count).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect()
}

fn samples(seconds: f64) -> usize {
    (seconds.max(0.0) * RATE as f64).round() as usize
}

/// Mixes every `audio` of the film. `None` when the film is silent.
pub fn mix(film: &Film, root: &Path) -> Result<Option<Sound>> {
    let list: Vec<&Audio> = film.audio.iter().filter(|a| a.on).collect();
    if list.is_empty() {
        return Ok(None);
    }
    let made: Vec<Result<Part>> = std::thread::scope(|s| {
        let work: Vec<_> = list.iter().map(|a| s.spawn(|| part(film, root, a))).collect();
        work.into_iter().map(|w| w.join().unwrap_or_else(|_| Err(anyhow!("The mixer stopped")))).collect()
    });
    let mut parts = vec![];
    for (made, a) in made.into_iter().zip(&list) {
        parts.push(made.map_err(|e| match (&a.file, a.line) {
            (Some(file), Some(line)) => anyhow!("{file} line {line}: {e:#}"),
            (None, Some(line)) => anyhow!("Line {line}: {e:#}"),
            _ => e,
        })?);
    }
    // A dip listens to the finished sound of the other parts, so a voice that fades out also lets go of the music.
    let dips: Vec<Option<Vec<f32>>> = list.iter().enumerate().map(|(i, a)| a.duck.as_ref().map(|d| dip(d, &parts, i, film.duration))).collect();
    for (p, dip) in parts.iter_mut().zip(dips) {
        if let Some(dip) = dip {
            let first = samples(p.at);
            for (i, frame) in p.samples.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let x = (first + i) as f32 / BLOCK as f32;
                let (n, k) = (x as usize, x.fract());
                let gain = dip.get(n).map_or(1.0, |a| a + (dip.get(n + 1).unwrap_or(a) - a) * k);
                frame.iter_mut().for_each(|v| *v *= gain);
            }
        }
    }
    let mut all = vec![0.0; samples(film.duration) * 2];
    for p in &parts {
        let first = samples(p.at) * 2;
        all.iter_mut().skip(first).zip(&p.samples).for_each(|(a, b)| *a += b);
    }
    Ok(Some(Sound { samples: all, parts }))
}

/// Values of a track between its frames, so a change in volume has no steps.
fn smooth(track: &Track, film: &Film, seconds: f64) -> f32 {
    let x = seconds * film.fps;
    let n = x.floor() as i64;
    let (a, b) = (track.number(n), track.number(n + 1));
    a + (b - a) * (x - n as f64) as f32
}

fn part(film: &Film, root: &Path, a: &Audio) -> Result<Part> {
    let length = samples(a.to - a.at);
    let need = if a.again { None } else { Some((a.to - a.at) * a.speed) };
    let dry = decode(&root.join(&a.source), a.start, need, a.speed)?;
    if dry.is_empty() {
        bail!("{} has no sound at {} s", a.source, a.start);
    }
    let mut out: Vec<f32> = if a.again { dry.iter().copied().cycle().take(length * 2).collect() } else { dry.iter().copied().take(length * 2).collect() };
    // A file can end before its span does. The fade and the timeline follow the real end.
    let end = (out.len() / 2) as f64 / RATE as f64;
    out.resize(length * 2, 0.0);
    for e in &a.effects {
        apply(e, &mut out, film, a.at);
    }
    let moves = a.gain.moves(1) || a.pan.moves(1);
    let level = |t: f64| {
        let (gain, pan) = (10f32.powf(smooth(&a.gain, film, t) / 20.0), smooth(&a.pan, film, t));
        [gain * (1.0 - pan.max(0.0)), gain * (1.0 + pan.min(0.0))]
    };
    let mut now = level(a.at);
    let rate = RATE as f64;
    for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        let local = i as f64 / rate;
        if moves && i % 16 == 0 {
            now = level(a.at + local);
        }
        let mut fade = 1.0f64;
        if a.fade_in > 0.0 {
            fade *= (local / a.fade_in).min(1.0);
        }
        if a.fade_out > 0.0 {
            fade *= ((end - local) / a.fade_out).clamp(0.0, 1.0);
        }
        let fade = (fade * std::f64::consts::FRAC_PI_2).sin() as f32; // an equal-power fade has no dip in the middle
        frame[0] *= now[0] * fade;
        frame[1] *= now[1] * fade;
    }
    Ok(Part { name: a.name.clone(), line: a.line, file: a.file.clone(), at: a.at, to: a.at + end, samples: out })
}

// ---------- Ducking ----------
const BLOCK: usize = 480; // 10 ms

/// The volume of a part, for each 10 ms of the film, while others with the name `under` play.
fn dip(d: &Duck, parts: &[Part], me: usize, duration: f64) -> Vec<f32> {
    let count = samples(duration) / BLOCK + 2;
    let mut on = vec![false; count];
    for p in parts.iter().enumerate().filter(|(i, p)| *i != me && p.name == d.under).map(|(_, p)| p) {
        let first = samples(p.at) / BLOCK;
        for (i, block) in p.samples.chunks(BLOCK * 2).enumerate() {
            let loud = (block.iter().map(|v| v * v).sum::<f32>() / block.len() as f32).sqrt();
            if let Some(o) = on.get_mut(first + i).filter(|_| loud > SILENT) {
                *o = true;
            }
        }
    }
    let step = BLOCK as f64 / RATE as f64;
    let near = |order: &mut dyn Iterator<Item = usize>| {
        let (mut out, mut last) = (vec![f64::MAX; count], f64::MAX);
        for i in order {
            last = if on[i] { 0.0 } else { last + step };
            out[i] = last;
        }
        out
    };
    let (since, until) = (near(&mut (0..count)), near(&mut (0..count).rev()));
    // A breath between two words does not bring the music back.
    const HOLD: f64 = 0.25;
    (0..count)
        .map(|i| {
            let breath = since[i] + until[i] < HOLD * 2.0;
            let k = if breath { 1.0 } else { (1.0 - until[i] / d.before.max(step)).max(1.0 - (since[i] - HOLD).max(0.0) / d.after).clamp(0.0, 1.0) };
            let k = k * k * (3.0 - 2.0 * k);
            10f64.powf(-d.by * k / 20.0) as f32
        })
        .collect()
}

// ---------- Effects ----------
fn apply(e: &Effect, out: &mut [f32], film: &Film, at: f64) {
    let option = |name: &str, i: usize| e.param(name).map_or(0.0, |t| smooth(t, film, at + i as f64 / RATE as f64));
    let moves = |name: &str| e.param(name).is_some_and(|t| t.moves(1));
    match e.kind.as_str() {
        "lowpass" | "highpass" => {
            let high = e.kind == "highpass";
            let mut filter = Filter::new(high, option("frequency", 0));
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                if i % 64 == 0 && moves("frequency") {
                    filter.tune(high, option("frequency", i));
                }
                filter.run(frame);
            }
        }
        "echo" => {
            let length = samples(option("time", 0) as f64).max(1) * 2;
            let repeat = option("repeat", 0);
            let mut line = vec![0.0f32; length];
            let mut mix = option("mix", 0);
            for i in 0..out.len() {
                if i % 128 == 0 && moves("mix") {
                    mix = option("mix", i / 2);
                }
                let late = line[i % length];
                line[i % length] = out[i] + late * repeat;
                out[i] += late * mix;
            }
        }
        "reverb" => {
            let mut rooms = [Room::new(option("size", 0), 0), Room::new(option("size", 0), 23)];
            let mut mix = option("mix", 0);
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                if i % 64 == 0 && moves("mix") {
                    mix = option("mix", i);
                }
                let both = (frame[0] + frame[1]) * 0.5;
                for (v, room) in frame.iter_mut().zip(&mut rooms) {
                    *v = *v * (1.0 - mix) + room.run(both) * mix;
                }
            }
        }
        "compress" => {
            let (threshold, ratio, gain) = (option("threshold", 0), option("ratio", 0).max(1.0), option("gain", 0));
            let (attack, release) = ((-1.0 / (0.005 * HZ)).exp(), (-1.0 / (0.12 * HZ)).exp());
            let mut level = 0.0f32;
            for frame in out.as_chunks_mut::<2>().0 {
                let now = frame[0].abs().max(frame[1].abs());
                let k = if now > level { attack } else { release };
                level = now + (level - now) * k;
                let over = (20.0 * level.max(1e-6).log10() - threshold).max(0.0);
                let g = 10f32.powf((gain - over * (1.0 - 1.0 / ratio)) / 20.0);
                frame.iter_mut().for_each(|v| *v *= g);
            }
        }
        _ => {}
    }
}

/// A second-order filter, for two channels.
struct Filter {
    b: [f32; 3],
    a: [f32; 2],
    past: [[f32; 2]; 2],
}

impl Filter {
    fn new(high: bool, frequency: f32) -> Self {
        let mut f = Self { b: [0.0; 3], a: [0.0; 2], past: [[0.0; 2]; 2] };
        f.tune(high, frequency);
        f
    }
    fn tune(&mut self, high: bool, frequency: f32) {
        let w = std::f32::consts::TAU * frequency.clamp(10.0, HZ * 0.45) / HZ;
        let (cos, alpha) = (w.cos(), w.sin() / std::f32::consts::SQRT_2);
        let top = if high { 1.0 + cos } else { 1.0 - cos };
        let all = 1.0 + alpha;
        self.b = [top / 2.0 / all, if high { -top } else { top } / all, top / 2.0 / all];
        self.a = [-2.0 * cos / all, (1.0 - alpha) / all];
    }
    fn run(&mut self, frame: &mut [f32]) {
        for (v, p) in frame.iter_mut().zip(&mut self.past) {
            let y = self.b[0] * *v + p[0];
            p[0] = self.b[1] * *v - self.a[0] * y + p[1];
            p[1] = self.b[2] * *v - self.a[1] * y;
            *v = y;
        }
    }
}

/// One channel of a room: eight combs side by side, then four all-pass filters (the Freeverb design).
struct Room {
    combs: Vec<(Vec<f32>, usize, f32)>,
    passes: Vec<(Vec<f32>, usize)>,
    keep: f32,
}

impl Room {
    fn new(size: f32, spread: usize) -> Self {
        let long = |n: usize| (n + spread) * RATE as usize / 44_100;
        Self {
            combs: [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617].map(|n| (vec![0.0; long(n)], 0, 0.0)).into(),
            passes: [556, 441, 341, 225].map(|n| (vec![0.0; long(n)], 0)).into(),
            keep: 0.7 + 0.28 * size.clamp(0.0, 1.0),
        }
    }
    fn run(&mut self, v: f32) -> f32 {
        let mut out = 0.0;
        for (line, at, dull) in &mut self.combs {
            let late = line[*at];
            *dull = late * 0.75 + *dull * 0.25;
            line[*at] = v * 0.09 + *dull * self.keep;
            *at = (*at + 1) % line.len();
            out += late;
        }
        for (line, at) in &mut self.passes {
            let late = line[*at];
            line[*at] = out + late * 0.5;
            out = late - out;
            *at = (*at + 1) % line.len();
        }
        out
    }
}

// ---------- Files ----------
type Key = (PathBuf, Option<SystemTime>, u64, Option<u64>, u64);

#[derive(Default)]
struct Cache {
    sounds: HashMap<Key, (Arc<Vec<f32>>, u64)>,
    heard: HashMap<(PathBuf, Option<SystemTime>), Arc<String>>,
    clock: u64,
}
static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

fn cache() -> std::sync::MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

fn changed(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Reads a part of a file as stereo at 48 kHz. It stays in memory, so the next mix does not read it again.
fn decode(path: &Path, start: f64, length: Option<f64>, speed: f64) -> Result<Arc<Vec<f32>>> {
    if !path.exists() {
        bail!("There is no file {}", path.display());
    }
    let key = (path.to_path_buf(), changed(path), start.to_bits(), length.map(f64::to_bits), speed.to_bits());
    {
        let mut c = cache();
        c.clock += 1;
        let now = c.clock;
        if let Some((s, used)) = c.sounds.get_mut(&key) {
            *used = now;
            return Ok(s.clone());
        }
    }
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-nostdin"]);
    if start > 0.0 {
        c.args(["-ss", &start.to_string()]);
    }
    if let Some(l) = length {
        c.args(["-t", &l.to_string()]);
    }
    c.arg("-i").arg(path).args(["-map", "0:a:0", "-vn"]);
    if speed != 1.0 {
        // One stretch filter can only halve the speed.
        let chain = if speed < 0.5 { format!("atempo=0.5,atempo={}", speed * 2.0) } else { format!("atempo={speed}") };
        c.args(["-af", &chain]);
    }
    let out = c.args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2", "pipe:1"]).stdin(Stdio::null()).output().context("ffmpeg is not installed")?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr);
        if why.contains("matches no streams") {
            bail!("{} has no sound", path.display());
        }
        bail!("ffmpeg cannot read the sound of {}: {}", path.display(), why.trim().lines().next().unwrap_or("no reason"));
    }
    let sound: Arc<Vec<f32>> = Arc::new(out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect());
    let mut c = cache();
    let now = c.clock;
    c.sounds.insert(key, (sound.clone(), now));
    while c.sounds.values().map(|(s, _)| s.len() * 4).sum::<usize>() > CACHE_BYTES && c.sounds.len() > 1 {
        let Some(oldest) = c.sounds.iter().min_by_key(|(_, (_, used))| *used).map(|(k, _)| k.clone()) else { break };
        c.sounds.remove(&oldest);
    }
    Ok(sound)
}

/// Writes stereo sound as a 24-bit WAV file.
pub fn write_wav(path: &Path, sound: &[f32]) -> Result<()> {
    let bytes = sound.len() as u32 * 3;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).with_context(|| format!("Cannot write {}", path.display()))?);
    f.write_all(b"RIFF")?;
    f.write_all(&(36 + bytes).to_le_bytes())?;
    f.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x02\0")?;
    f.write_all(&RATE.to_le_bytes())?;
    f.write_all(&(RATE * 6).to_le_bytes())?;
    f.write_all(b"\x06\0\x18\0data")?;
    f.write_all(&bytes.to_le_bytes())?;
    for v in sound {
        f.write_all(&((v.clamp(-1.0, 1.0) * 8_388_607.0) as i32).to_le_bytes()[..3])?;
    }
    f.flush()?;
    Ok(())
}

/// Loudness in LUFS and the highest true peak in dB.
pub fn measure(path: &Path, raw: bool) -> Result<(f64, f64)> {
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-nostdin"]);
    if raw {
        c.args(["-f", "f32le", "-ar", &RATE.to_string(), "-ac", "2"]);
    }
    let out = c.arg("-i").arg(path).args(["-vn", "-af", "ebur128=peak=true:framelog=quiet", "-f", "null", "-"]).output().context("ffmpeg is not installed")?;
    let text = String::from_utf8_lossy(&out.stderr);
    let value = |name: &str| {
        text.lines().rev().map(str::trim).find_map(|l| l.strip_prefix(name)).and_then(|v| match v.split_whitespace().next()? {
            "-inf" => Some(-120.0),
            v => v.parse::<f64>().ok(),
        })
    };
    Ok((value("I:").context("ffmpeg cannot measure the loudness")?, value("Peak:").context("ffmpeg cannot measure the peak")?))
}

// ---------- Listening ----------
/// How loud each moment is, and where something starts.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Heard {
    pub duration: f64,
    /// Values in one second.
    pub rate: f64,
    pub levels: Levels,
    /// Second and strength, 0 to 1, of each start.
    pub hits: Vec<(f64, f32)>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Levels {
    pub all: Vec<f32>,
    pub low: Vec<f32>,
    pub mid: Vec<f32>,
    pub high: Vec<f32>,
}

/// Lets a film script listen to its sounds.
pub struct Listener;

impl native_editor_core::Ears for Listener {
    fn hear(&self, file: &Path) -> Result<Arc<String>, String> {
        let key = (file.to_path_buf(), changed(file));
        if let Some(h) = cache().heard.get(&key) {
            return Ok(h.clone());
        }
        let heard = listen(file).and_then(|h| Ok(Arc::new(serde_json::to_string(&h)?))).map_err(|e| format!("{e:#}"))?;
        cache().heard.insert(key, heard.clone());
        Ok(heard)
    }
}

/// Listens to a whole file.
pub fn listen(path: &Path) -> Result<Heard> {
    let sound = decode(path, 0.0, None, 1.0)?;
    let mono: Vec<f32> = sound.as_chunks::<2>().0.iter().map(|f| (f[0] + f[1]) * 0.5).collect();
    let band = |low: f32, high: f32| {
        let (mut a, mut b) = (Filter::new(true, low), Filter::new(false, high));
        let mut out = mono.clone();
        for v in &mut out {
            let mut one = [*v];
            a.run(&mut one);
            b.run(&mut one);
            *v = one[0];
        }
        out
    };
    let bands = [band(30.0, 160.0), band(160.0, 2000.0), band(2000.0, 12000.0)];
    let level = |s: &[f32]| {
        const STEP: usize = RATE as usize / 100;
        let mut out: Vec<f32> = (0..s.len() / STEP)
            .map(|i| {
                let from = (i * STEP).saturating_sub(STEP);
                let part = &s[from..((i + 2) * STEP).min(s.len())]; // 30 ms around the moment
                (part.iter().map(|v| v * v).sum::<f32>() / part.len() as f32).sqrt()
            })
            .collect();
        let top = out.iter().copied().fold(1e-6, f32::max);
        out.iter_mut().for_each(|v| *v = (*v / top * 1000.0).round() / 1000.0);
        out
    };
    Ok(Heard {
        duration: mono.len() as f64 / RATE as f64,
        rate: 100.0,
        levels: Levels { all: level(&mono), low: level(&bands[0]), mid: level(&bands[1]), high: level(&bands[2]) },
        hits: starts(&bands),
    })
}

/// Finds where sounds start: a fast rise in one of three bands. The time is the start of the rise, not its loudest point.
fn starts(bands: &[Vec<f32>; 3]) -> Vec<(f64, f32)> {
    const HOP: usize = 96; // 2 ms
    const BACK: usize = 6; // a rise within 12 ms
    let count = bands[0].len() / HOP;
    let mut rise = vec![0.0f32; count];
    for (s, weight) in bands.iter().zip([1.0, 0.7, 0.5]) {
        let power: Vec<f32> = (0..count)
            .map(|i| {
                let part = &s[i * HOP..((i * HOP) + HOP * 3).min(s.len())];
                part.iter().map(|v| v * v).sum::<f32>() / part.len().max(1) as f32
            })
            .collect();
        let top = power.iter().copied().fold(1e-9, f32::max);
        let loud: Vec<f32> = power.iter().map(|p| (p / top + 1e-3).ln()).collect();
        for i in BACK..count {
            rise[i] += (loud[i] - loud[i - BACK]).max(0.0) * weight * (power[i] / top).sqrt().sqrt();
        }
    }
    let top = rise.iter().copied().fold(0.0, f32::max);
    if top <= 0.05 {
        return vec![];
    }
    let mut out: Vec<(f64, f32)> = vec![];
    const NEAR: usize = 25; // two starts are at least 50 ms apart
    for i in 0..count {
        let around = &rise[i.saturating_sub(NEAR)..(i + NEAR).min(count)];
        let strength = rise[i] / top;
        if strength < 0.08 || around.iter().any(|v| *v > rise[i]) || out.last().is_some_and(|(t, _)| (i * HOP) as f64 / RATE as f64 - t < 0.05) {
            continue;
        }
        // Walk back to the foot of the rise.
        let mut foot = i;
        while foot > 0 && rise[foot - 1] > rise[i] * 0.2 && i - foot < NEAR {
            foot -= 1;
        }
        out.push((((foot * HOP) as f64 / RATE as f64 * 1000.0).round() / 1000.0, (strength * 1000.0).round() / 1000.0));
    }
    out
}
