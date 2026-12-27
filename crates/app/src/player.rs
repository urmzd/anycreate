//! Plays the sound of the film. While it plays, the sound is the clock.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use native_editor_render::sound::{RATE, Sound};
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};

#[derive(Default)]
struct Shared {
    sound: Mutex<Option<Arc<Sound>>>,
    playing: AtomicBool,
    /// Film seconds of the next sample, as bits.
    next: AtomicU64,
    /// Seconds between a sample and the moment a person hears it, as bits.
    delay: AtomicU64,
}

#[derive(Default)]
pub struct Player {
    shared: Arc<Shared>,
    stream: Option<cpal::Stream>,
    /// The clock of a film without sound, or of a computer without speakers.
    started: Option<(Instant, f64)>,
}

impl Player {
    pub fn set_sound(&mut self, sound: Option<Arc<Sound>>) {
        *self.shared.sound.lock().unwrap_or_else(|e| e.into_inner()) = sound;
    }

    /// The film has a sound now, but the clock runs without it.
    pub fn misses_sound(&self) -> bool {
        self.started.is_some() && self.has_sound()
    }

    fn has_sound(&self) -> bool {
        self.shared.sound.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    pub fn play(&mut self, from: f64) {
        self.shared.next.store(from.to_bits(), Relaxed);
        if self.has_sound() && self.stream.is_none() {
            self.stream = open(self.shared.clone());
        }
        let heard = self.has_sound() && self.stream.as_ref().is_some_and(|s| s.play().is_ok());
        self.started = (!heard).then(|| (Instant::now(), from));
        self.shared.playing.store(true, Relaxed);
    }

    pub fn pause(&mut self) {
        self.shared.playing.store(false, Relaxed);
        self.started = None;
        if let Some(s) = &self.stream {
            let _ = s.pause();
        }
    }

    /// The film second that a person hears now.
    pub fn now(&self) -> f64 {
        match self.started {
            Some((at, from)) => from + at.elapsed().as_secs_f64(),
            None => (f64::from_bits(self.shared.next.load(Relaxed)) - f64::from_bits(self.shared.delay.load(Relaxed))).max(0.0),
        }
    }
}

fn open(shared: Arc<Shared>) -> Option<cpal::Stream> {
    let device = cpal::default_host().default_output_device()?;
    let config: cpal::StreamConfig = device.default_output_config().ok()?.into();
    let (channels, rate) = (config.channels as usize, config.sample_rate as f64);
    let play = move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
        out.fill(0.0);
        if !shared.playing.load(Relaxed) {
            return;
        }
        let time = info.timestamp();
        let delay = time.playback.duration_since(time.callback).as_secs_f64().min(0.5);
        let sound = shared.sound.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let from = f64::from_bits(shared.next.load(Relaxed));
        let frames = out.len() / channels.max(1);
        if let Some(s) = sound {
            for (i, frame) in out.chunks_mut(channels.max(1)).enumerate() {
                let at = (from + i as f64 / rate) * RATE as f64;
                let (n, k) = (at as usize * 2, at.fract() as f32);
                let ear = |side: usize| s.samples.get(n + side).map_or(0.0, |a| a + (s.samples.get(n + 2 + side).unwrap_or(a) - a) * k);
                match frame {
                    [one] => *one = (ear(0) + ear(1)) / 2.0,
                    [left, right, ..] => (*left, *right) = (ear(0).clamp(-1.0, 1.0), ear(1).clamp(-1.0, 1.0)),
                    [] => {}
                }
            }
        }
        shared.delay.store((delay + frames as f64 / rate).to_bits(), Relaxed);
        shared.next.store((from + frames as f64 / rate).to_bits(), Relaxed);
    };
    device.build_output_stream(config, play, |e| eprintln!("The sound stopped: {e}"), None).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// Plays silence on the real speakers. Run it by hand: cargo test -- --ignored the_sound_is_the_clock
    #[test]
    #[ignore = "needs a sound device"]
    fn the_sound_is_the_clock() {
        let mut p = Player::default();
        p.set_sound(Some(Arc::new(Sound { samples: vec![0.0; RATE as usize * 2 * 4], parts: vec![] })));
        p.play(1.0);
        assert!(p.started.is_none(), "the sound device plays, so the sound is the clock");
        std::thread::sleep(Duration::from_millis(500));
        let (at, before) = (Instant::now(), p.now());
        std::thread::sleep(Duration::from_millis(1000));
        let went = p.now() - before;
        assert!((went - at.elapsed().as_secs_f64()).abs() < 0.03, "the clock went {went:.3} s in one second");
        p.pause();
        let rest = p.now();
        std::thread::sleep(Duration::from_millis(100));
        assert!((p.now() - rest).abs() < 0.03, "a pause stops the clock");
    }

    #[test]
    fn a_film_without_sound_has_a_clock() {
        let mut p = Player::default();
        p.play(2.0);
        std::thread::sleep(Duration::from_millis(50));
        assert!(p.now() >= 2.05 && p.now() < 2.5);
    }
}
