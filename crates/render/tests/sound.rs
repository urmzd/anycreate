//! Makes sounds with known times and levels, then checks what the mixer and the listener do with them.

use native_editor_core::{Film, LIB, run_with};
use native_editor_render::sound::{Listener, RATE, Sound, listen, measure, mix, write_wav};
use std::{f32::consts::TAU, path::Path, rc::Rc};

struct Studio(tempfile::TempDir);

impl Studio {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }
    /// Writes a sound: a function of the second gives the value of both channels.
    fn record(&self, name: &str, seconds: f32, wave: impl Fn(f32) -> f32) {
        let samples: Vec<f32> = (0..(seconds * RATE as f32) as usize).flat_map(|i| [wave(i as f32 / RATE as f32); 2]).collect();
        write_wav(&self.0.path().join(name), &samples).unwrap();
    }
    fn film(&self, source: &str) -> Film {
        run_with(source, &self.0.path().join("film.js"), Rc::new(Listener)).unwrap_or_else(|e| panic!("{e}\n{source}")).film
    }
    fn mix(&self, source: &str) -> Sound {
        mix(&self.film(source), self.0.path()).unwrap().unwrap()
    }
    fn error(&self, source: &str) -> String {
        match run_with(source, &self.0.path().join("film.js"), Rc::new(Listener)) {
            Err(e) => e.to_string(),
            Ok(l) => format!("{:#}", mix(&l.film, self.0.path()).err().expect("the sound must fail")),
        }
    }
}

fn tone(hertz: f32, level: f32) -> impl Fn(f32) -> f32 {
    move |t| (t * hertz * TAU).sin() * level
}
/// Short drums at these seconds.
fn drums(at: &'static [f32]) -> impl Fn(f32) -> f32 {
    move |t| at.iter().filter(|a| t >= **a).map(|a| ((t - a) * 70.0 * TAU).sin() * (-(t - a) * 18.0).exp() * 0.7).sum()
}
/// The loudness of one channel around a second.
fn level(s: &[f32], second: f64, channel: usize) -> f32 {
    let from = (second * RATE as f64) as usize;
    let part: Vec<f32> = (from..from + 2400).filter_map(|i| s.get(i * 2 + channel)).copied().collect();
    (part.iter().map(|v| v * v).sum::<f32>() / part.len().max(1) as f32).sqrt()
}
fn db(a: f32, b: f32) -> f32 {
    20.0 * (a / b).log10()
}
#[track_caller]
fn near(a: f32, b: f32, within: f32) {
    assert!((a - b).abs() <= within, "{a} is not {b}");
}

#[test]
fn volume_changes_over_time_and_pan_moves_left_and_right() {
    let s = Studio::new();
    s.record("tone.wav", 4.0, tone(440.0, 0.5));
    let plain = s.mix("film({ duration: 4 }); audio('tone.wav');");
    assert_eq!(plain.samples.len(), 4 * RATE as usize * 2);
    let moving = s.mix("film({ duration: 4 }); audio('tone.wav', { gain: keys([1, 0], [3, -20, 'linear']) });");
    for (t, want) in [(0.5, 0.0), (2.0, -10.0), (3.5, -20.0)] {
        near(db(level(&moving.samples, t, 0), level(&plain.samples, t, 0)), want, 0.3);
    }
    let left = s.mix("film({ duration: 4 }); audio('tone.wav', { pan: -1 });");
    assert!(level(&left.samples, 1.0, 0) > 0.3 && level(&left.samples, 1.0, 1) < 0.001);
}

#[test]
fn a_sound_starts_ends_fades_and_loops_where_the_script_says() {
    let s = Studio::new();
    s.record("tone.wav", 1.0, tone(440.0, 0.5));
    let m = s.mix("film({ duration: 4 }); audio('tone.wav', { at: 1, to: 1.8, start: 0.1 });");
    let first = m.samples.iter().position(|v| v.abs() > 0.01).unwrap() / 2;
    assert!(first.abs_diff(RATE as usize) < 20, "starts at sample {first}");
    assert_eq!(level(&m.samples, 1.9, 0), 0.0);
    let m = s.mix("film({ duration: 4 }); audio('tone.wav', { loop: true, fadeIn: 1, fadeOut: 1 });");
    assert!(level(&m.samples, 2.6, 0) > 0.3, "the loop plays on");
    assert!(level(&m.samples, 0.1, 0) < 0.08 && level(&m.samples, 3.9, 0) < 0.08);
    let short = s.mix("film({ duration: 4 }); audio('tone.wav', { at: 1, fadeOut: 0.5 });");
    assert!((short.parts[0].to - 2.0).abs() < 0.001, "the part ends with its file");
    assert!(level(&short.samples, 1.93, 0) < 0.08, "the fade follows the end of the file");
    let slow = s.mix("film({ duration: 4 }); audio('tone.wav', { speed: 0.5 });");
    assert!(level(&slow.samples, 1.7, 0) > 0.2 && level(&slow.samples, 2.3, 0) < 0.01, "half speed takes twice as long");
}

#[test]
fn music_dips_under_a_voice_and_comes_back() {
    let s = Studio::new();
    s.record("music.wav", 8.0, tone(200.0, 0.4));
    s.record("voice.wav", 2.0, |t| if (0.9..1.05).contains(&t) { 0.0 } else { (t * 900.0 * TAU).sin() * 0.3 });
    let m = s.mix("film({ duration: 8 }); audio('music.wav', { name: 'Music', duck: { under: 'Voice', by: 12, before: 0.2, after: 0.5 } }); audio('voice.wav', { name: 'Voice', at: 3 });");
    let music = &m.parts[0].samples;
    let full = level(music, 1.0, 0);
    let dip = |t| db(level(music, t, 0), full);
    near(dip(2.6), 0.0, 0.1);
    near(dip(3.5), -12.0, 0.2);
    near(dip(3.96), -12.0, 0.2); // a breath in the voice keeps the music down
    assert!(dip(5.45) < -2.0 && dip(5.45) > -11.0, "on its way back: {}", dip(5.45));
    near(dip(6.2), 0.0, 0.1);
    assert!(dip(2.95) < -8.0, "down before the first word: {}", dip(2.95));
}

#[test]
fn the_parts_add_up_to_the_mix() {
    let s = Studio::new();
    s.record("a.wav", 2.0, tone(200.0, 0.3));
    s.record("b.wav", 2.0, tone(700.0, 0.2));
    let m = s.mix("film({ duration: 3 }); audio('a.wav', { gain: -3 }); audio('b.wav', { at: 0.5, pan: 0.4 }); audio('b.wav', { on: false });");
    assert_eq!(m.parts.len(), 2);
    for i in (0..m.samples.len()).step_by(997) {
        let sum: f32 = m.parts.iter().map(|p| i.checked_sub((p.at * RATE as f64) as usize * 2).and_then(|i| p.samples.get(i)).copied().unwrap_or(0.0)).sum();
        near(m.samples[i], sum, 1e-5);
    }
}

#[test]
fn sound_effects_do_what_they_say() {
    let s = Studio::new();
    s.record("two.wav", 2.0, |t| tone(100.0, 0.3)(t) + tone(6000.0, 0.3)(t));
    s.record("low.wav", 2.0, tone(100.0, 0.3));
    s.record("high.wav", 2.0, tone(6000.0, 0.3));
    s.record("click.wav", 2.0, |t| if t < 0.01 { 0.8 } else { 0.0 });
    s.record("loud.wav", 2.0, tone(440.0, 1.0));
    s.record("quiet.wav", 2.0, tone(440.0, 0.1));
    let one = |file: &str, effect: &str, t: f64| level(&s.mix(&format!("film({{ duration: 2 }}); audio('{file}', {{ effects: [{effect}] }});")).samples, t, 0);
    let raw = |file: &str| one(file, "", 1.0);
    near(db(one("low.wav", "lowpass(800)", 1.0), raw("low.wav")), 0.0, 0.2);
    assert!(db(one("high.wav", "lowpass(800)", 1.0), raw("high.wav")) < -30.0);
    assert!(db(one("low.wav", "highpass(1000)", 1.0), raw("low.wav")) < -35.0);
    let sweep = |t| one("high.wav", "lowpass(keys([0, 300], [2, 18000, 'linear']))", t);
    assert!(sweep(0.2) < sweep(1.7) * 0.2, "a filter can open over time");
    assert!(one("click.wav", "echo({ time: 0.5, mix: 0.5 })", 0.499) > 0.05);
    assert!(one("click.wav", "echo({ time: 0.5, mix: 0.5 })", 0.3) < 1e-4);
    assert!(one("click.wav", "reverb({ mix: 0.5, size: 0.8 })", 0.6) > 1e-4, "a room rings on");
    assert_eq!(one("click.wav", "reverb({ mix: 0 })", 0.6), 0.0);
    let gap = |effect: &str| db(one("loud.wav", effect, 1.0), one("quiet.wav", effect, 1.0));
    near(gap(""), 20.0, 0.2);
    assert!(gap("compress({ threshold: -30, ratio: 4 })") < 10.0);
}

#[test]
fn every_sound_effect_of_the_library_changes_the_sound() {
    let s = Studio::new();
    s.record("mix.wav", 2.0, |t| drums(&[0.1, 0.6, 1.1])(t) + tone(5000.0, 0.1)(t));
    let plain = s.mix("film({ duration: 2 }); audio('mix.wav');");
    for (name, effect) in LIB.sound_effects.iter() {
        let made = s.mix(&format!("film({{ duration: 2 }}); audio('mix.wav', {{ effects: [{}] }});", effect.snippet));
        let moved = made.samples.iter().zip(&plain.samples).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(moved > 0.01, "{name} changes nothing");
        assert!(made.samples.iter().all(|v| v.is_finite() && v.abs() < 4.0), "{name} runs away");
    }
}

#[test]
fn the_listener_finds_where_drums_start() {
    const AT: &[f32] = &[0.513, 1.007, 1.75, 2.25, 3.333, 4.8];
    let s = Studio::new();
    s.record("drums.wav", 6.0, |t| drums(AT)(t) + tone(330.0, 0.02)(t));
    let heard = listen(&s.0.path().join("drums.wav")).unwrap();
    let found: Vec<f64> = heard.hits.iter().filter(|h| h.1 > 0.3).map(|h| h.0).collect();
    assert_eq!(found.len(), AT.len(), "{:?}", heard.hits);
    for (f, a) in found.iter().zip(AT) {
        assert!((f - *a as f64).abs() < 0.010, "a drum at {a} is found at {f}");
    }
}

#[test]
fn the_picture_can_follow_the_music() {
    let s = Studio::new();
    s.record("drums.wav", 6.0, drums(&[1.0, 2.5, 4.0]));
    let f = s.film("film({ duration: 6 }); const song = audio('drums.wav', { at: 1, start: 0.5 }); marker(song.near(2.9)); for (const t of song.hits()) marker(t); solid({ opacity: (t) => song.level(t, 'low') });");
    // Second 1 of the file is second 1.5 of the film.
    for (m, want) in f.markers.iter().zip([3.0, 1.5, 3.0, 4.5]) {
        near(m.at as f32, want, 0.011);
    }
    assert_eq!(f.markers.len(), 4);
    let light = |t: f64| f.layers[0].opacity.number((t * 30.0) as i64);
    assert!(light(3.04) > 0.4 && light(2.9) < 0.05 && light(0.5) == 0.0, "{} {} {}", light(3.04), light(2.9), light(0.5));
}

#[test]
fn a_clip_can_play_its_own_sound() {
    let s = Studio::new();
    s.record("voice.wav", 3.0, tone(440.0, 0.4));
    let clip = s.0.path().join("clip.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "color=red:s=64x64:r=30:d=3", "-i"])
        .arg(s.0.path().join("voice.wav"))
        .args(["-c:a", "aac", "-shortest"])
        .arg(&clip)
        .status()
        .unwrap();
    assert!(made.success());
    let source = "film({ duration: 4 }); video('clip.mp4', { at: 1, to: 2, sound: true });";
    assert_eq!(s.film(source).audio[0].name, "clip.mp4 sound");
    let m = s.mix(source);
    assert!(level(&m.samples, 1.5, 0) > 0.2 && level(&m.samples, 0.5, 0) == 0.0 && level(&m.samples, 2.5, 0) == 0.0);
}

#[test]
fn mistakes_in_sound_name_the_line_and_the_fix() {
    let s = Studio::new();
    s.record("tone.wav", 1.0, tone(440.0, 0.5));
    for (source, words) in [
        ("film({ duration: 2 });\naudio('none.wav');", "Line 2: There is no file"),
        ("audio('tone.wav', { volume: 1 });", "has no option 'volume'"),
        ("audio('tone.wav', { name: 'Music', duck: 'Voice' });", "there is no other sound named 'Voice'"),
        ("audio('tone.wav', { name: 'Music', duck: 'Voise' });\naudio('tone.wav', { name: 'Voice' });", "Did you mean 'Voice'?"),
        ("audio('tone.wav', { effects: [blur(4)] });", "blur is an effect for the picture"),
        ("adjustment(reverb(0.2));", "reverb is a sound effect"),
        ("audio('tone.wav', { pan: 3 });", "audio pan must be 1 or less"),
        ("\nconst a = audio('none.wav'); a.hits();", "Line 2: audio('none.wav'): There is no file"),
        ("video('tone.wav', { sound: true, speed: keys([0, 1], [1, 2]) });", "needs one steady speed"),
        ("audio('tone.wav', { start: 9 });", "has no sound at 9 s"),
    ] {
        let e = s.error(source);
        assert!(e.contains(words), "{source}\n{e}");
    }
}

#[test]
fn a_wav_file_reads_back_as_it_was_written() {
    let s = Studio::new();
    s.record("tone.wav", 3.0, tone(1000.0, 0.5));
    let (_, peak) = measure(Path::new(&s.0.path().join("tone.wav")), false).unwrap();
    near(peak as f32, -6.0, 0.2);
}
