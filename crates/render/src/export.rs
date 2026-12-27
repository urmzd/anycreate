//! Export: stills, and films with sound.

use crate::{
    compositor::{Compositor, Problem},
    gpu::Picture,
    sound,
};
use anyhow::{Context, Result, anyhow, bail};
use native_editor_core::Film;
use serde::Serialize;
use std::{
    collections::VecDeque,
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc::{Receiver, channel, sync_channel},
    time::Instant,
};

/// Frames that the GPU draws while older ones are on their way to the encoder.
const IN_FLIGHT: usize = 3;
const PEAK_LIMIT: f64 = -1.0;

/// What the finished file holds, measured from the file itself.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub file: PathBuf,
    pub seconds: f64,
    pub frames: i64,
    pub fps: f64,
    pub size: [u32; 2],
    pub bytes: u64,
    /// Loudness in LUFS. Nothing when the film is silent.
    pub loudness: Option<f64>,
    /// Highest peak in dB.
    pub peak: Option<f64>,
    pub took: f64,
    pub problems: Vec<Problem>,
    /// What is wrong with the file. Empty when every check passed.
    pub warnings: Vec<String>,
}

/// Reads an `Rgba8Unorm` texture back as RGBA bytes.
pub fn read(renderer: &Compositor, picture: &Picture) -> Result<Vec<u8>> {
    let [w, h] = picture.size;
    let row = (w * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = buffer(renderer, row as u64 * h as u64);
    let mut encoder = renderer.gpu.device.create_command_encoder(&Default::default());
    copy(&mut encoder, picture, &buffer, 0, row);
    renderer.gpu.queue.submit([encoder.finish()]);
    let ready = map(&buffer);
    wait(renderer, &ready)?;
    let view = buffer.slice(..).get_mapped_range().map_err(|e| anyhow!("{e:?}"))?;
    Ok(view.chunks(row as usize).flat_map(|r| r[..w as usize * 4].to_vec()).collect())
}

/// Draws one frame and saves it as a PNG.
pub fn still(renderer: &mut Compositor, film: &Film, frame: i64, size: [u32; 2], path: &Path) -> Result<Vec<Problem>> {
    let target = screen(renderer, size);
    let problems = renderer.draw_to(film, frame, &target);
    let bytes = read(renderer, &target)?;
    image::save_buffer(path, &bytes, size[0], size[1], image::ExtendedColorType::Rgba8).with_context(|| format!("Cannot write {}", path.display()))?;
    Ok(problems)
}

/// A texture that the screen can show and `read` can read.
pub fn screen(renderer: &Compositor, size: [u32; 2]) -> Picture {
    use wgpu::TextureUsages as U;
    Picture::new(&renderer.gpu, size, wgpu::TextureFormat::Rgba8Unorm, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC)
}

/// Draws the whole film, encodes it with its sound, and measures the result.
/// `go_on` gets the finished part, 0 to 1. The export stops when it returns false, and leaves no file.
pub fn export(renderer: &mut Compositor, film: &Film, root: &Path, out: &Path, mut go_on: impl FnMut(f32) -> bool) -> Result<Option<Report>> {
    let started = Instant::now();
    let folder = tempfile::tempdir()?; // work outside the target folder: a sync service must never see half a film
    let part = folder.path().join("film.mp4");
    let sound = sound::mix(film, root)?;

    let [w, h] = film.size;
    let mut c = Command::new("ffmpeg");
    c.args([
        "-v",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "nv12",
        "-color_range",
        "tv",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
    ]);
    c.args(["-video_size", &format!("{w}x{h}"), "-framerate", &film.fps.to_string(), "-i", "pipe:0"]);
    if let Some(s) = &sound {
        let raw = folder.path().join("sound.f32");
        std::fs::write(&raw, bytemuck::cast_slice(&s.samples))?;
        let (loudness, _) = sound::measure(&raw, true)?;
        // A silent mix has no loudness to match.
        let gain = if loudness > -70.0 { film.loudness - loudness } else { 0.0 };
        c.args(["-f", "f32le", "-ar", &sound::RATE.to_string(), "-ac", "2", "-i"]).arg(&raw);
        // The limiter works at four times the rate, so it also catches peaks between two samples.
        c.args(["-af", &format!("volume={gain:.2}dB,aresample=192000,alimiter=limit=0.79:level=false:attack=2:release=60,aresample={}", sound::RATE)]);
        c.args(["-c:a", "aac", "-b:a", "256k"]);
    }
    let rate = (w as f64 * h as f64 * film.fps * 0.32 / 1e6).clamp(4.0, 120.0);
    if hardware() {
        c.args(["-c:v", "h264_videotoolbox", "-profile:v", "high", "-b:v", &format!("{rate:.0}M"), "-allow_sw", "1"]);
    } else {
        c.args(["-c:v", "libx264", "-preset", "medium", "-crf", "16", "-pix_fmt", "yuv420p"]);
    }
    c.args(["-color_range", "tv", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart"]).arg(&part);
    let mut child = c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped()).spawn().context("ffmpeg is not installed")?;
    let mut pipe = child.stdin.take().context("ffmpeg has no input")?;
    let (send, frames) = sync_channel::<Vec<u8>>(IN_FLIGHT);
    let writer = std::thread::spawn(move || frames.iter().try_for_each(|f| pipe.write_all(&f)));

    let drawn = draw_all(renderer, film, |f| send.send(f).map_err(|_| anyhow!("The encoder stopped")), &mut go_on);
    drop(send);
    let written = writer.join().map_err(|_| anyhow!("The encoder stopped"))?;
    if !matches!(drawn, Ok(Some(_))) {
        let _ = child.kill();
    }
    let mut reason = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut reason);
    }
    let status = child.wait()?;
    let problems = match drawn {
        Ok(None) => return Ok(None),
        Ok(Some(problems)) => problems,
        Err(e) if reason.trim().is_empty() => return Err(e),
        Err(_) => bail!("ffmpeg cannot encode the film: {}", reason.trim()),
    };
    if !status.success() || written.is_err() {
        bail!("ffmpeg cannot encode the film: {}", reason.trim());
    }

    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(&part, out).is_err() {
        // Another disk: copy beside the target, then swap, so the target is always a whole film.
        let beside = out.with_extension("part");
        std::fs::copy(&part, &beside).with_context(|| format!("Cannot write {}", out.display()))?;
        std::fs::rename(&beside, out)?;
    }
    check(film, out, sound.is_some(), started, problems).map(Some)
}

fn check(film: &Film, out: &Path, sound: bool, started: Instant, problems: Vec<Problem>) -> Result<Report> {
    let clip = crate::media::probe(out, None)?;
    let heard = if sound { Some(sound::measure(out, false)?) } else { None };
    let mut warnings = vec![];
    if clip.frames != film.frames() {
        warnings.push(format!("The file has {} frames. The film has {}", clip.frames, film.frames()));
    }
    if (clip.fps - film.fps).abs() > 0.01 {
        warnings.push(format!("The file runs at {:.2} frames in one second. The film runs at {}", clip.fps, film.fps));
    }
    if let Some((loudness, peak)) = heard {
        if loudness > -70.0 && (loudness - film.loudness).abs() > 1.0 {
            warnings.push(format!("The sound is {loudness:.1} LUFS. The film asks for {}", film.loudness));
        }
        if peak > PEAK_LIMIT {
            warnings.push(format!("The sound peaks at {peak:.1} dB, above {PEAK_LIMIT} dB. It can distort"));
        }
    }
    Ok(Report {
        file: out.to_path_buf(),
        seconds: clip.duration,
        frames: clip.frames,
        fps: clip.fps,
        size: [clip.width, clip.height],
        bytes: std::fs::metadata(out)?.len(),
        loudness: heard.map(|h| h.0),
        peak: heard.map(|h| h.1),
        took: started.elapsed().as_secs_f64(),
        problems,
        warnings,
    })
}

struct Slot {
    y: Picture,
    uv: Picture,
    buffer: wgpu::Buffer,
}

fn draw_all(
    renderer: &mut Compositor,
    film: &Film,
    mut send: impl FnMut(Vec<u8>) -> Result<()>,
    go_on: &mut impl FnMut(f32) -> bool,
) -> Result<Option<Vec<Problem>>> {
    let [w, h] = film.size;
    let row = w.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
    let (all, mut problems) = (film.frames(), vec![]);
    let mut free: Vec<Slot> = (0..IN_FLIGHT)
        .map(|_| {
            let make = |size, format| Picture::new(&renderer.gpu, size, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
            Slot {
                y: make([w, h], wgpu::TextureFormat::R8Unorm),
                uv: make([w / 2, h / 2], wgpu::TextureFormat::Rg8Unorm),
                buffer: buffer(renderer, row as u64 * h as u64 * 3 / 2),
            }
        })
        .collect();
    let mut busy: VecDeque<(Slot, Ready)> = VecDeque::new();
    let mut finish = |renderer: &Compositor, (slot, ready): (Slot, Ready)| -> Result<Slot> {
        wait(renderer, &ready)?;
        let mut frame = Vec::with_capacity(w as usize * h as usize * 3 / 2);
        {
            let view = slot.buffer.slice(..).get_mapped_range().map_err(|e| anyhow!("{e:?}"))?;
            for r in view.chunks(row as usize) {
                frame.extend_from_slice(&r[..w as usize]);
            }
        }
        slot.buffer.unmap();
        send(frame)?;
        Ok(slot)
    };
    for n in 0..all {
        if !go_on(n as f32 / all as f32) {
            return Ok(None);
        }
        let slot = match free.pop() {
            Some(s) => s,
            None => finish(renderer, busy.pop_front().context("No frame is on its way")?)?,
        };
        let found = renderer.draw_yuv(film, n, &slot.y, &slot.uv, |encoder| {
            copy(encoder, &slot.y, &slot.buffer, 0, row);
            copy(encoder, &slot.uv, &slot.buffer, row as u64 * h as u64, row);
        });
        for p in found {
            if !problems.contains(&p) {
                problems.push(p);
            }
        }
        let ready = map(&slot.buffer);
        busy.push_back((slot, ready));
    }
    while let Some(next) = busy.pop_front() {
        finish(renderer, next)?;
    }
    go_on(1.0);
    Ok(Some(problems))
}

fn hardware() -> bool {
    cfg!(target_os = "macos")
}

type Ready = Receiver<Result<(), wgpu::BufferAsyncError>>;

fn buffer(renderer: &Compositor, size: u64) -> wgpu::Buffer {
    renderer.gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}

fn copy(encoder: &mut wgpu::CommandEncoder, picture: &Picture, buffer: &wgpu::Buffer, offset: u64, row: u32) {
    let layout = wgpu::TexelCopyBufferLayout { offset, bytes_per_row: Some(row), rows_per_image: None };
    encoder.copy_texture_to_buffer(picture.texture.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer, layout }, picture.texture.size());
}

fn map(buffer: &wgpu::Buffer) -> Ready {
    let (send, ready) = channel();
    buffer.slice(..).map_async(wgpu::MapMode::Read, move |r| drop(send.send(r)));
    ready
}

fn wait(renderer: &Compositor, ready: &Ready) -> Result<()> {
    loop {
        match ready.try_recv() {
            Ok(done) => return done.map_err(|e| anyhow!("The GPU did not return the picture: {e}")),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => bail!("The GPU did not return the picture"),
            Err(_) => renderer.gpu.device.poll(wgpu::PollType::wait_indefinitely()).map(drop).map_err(|e| anyhow!("{e:?}"))?,
        }
    }
}
