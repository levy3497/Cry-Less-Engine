use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig};
use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
        mpsc::{self, Sender},
    },
    time::Duration,
};

#[derive(Default)]
pub(crate) struct VictoryAudio {
    won: bool,
    output: Option<Output>,
}

struct Output {
    signal: Arc<AtomicU64>,
    // Dropping the sender releases the worker and its stream.
    _lifetime: Sender<()>,
}

impl VictoryAudio {
    pub(crate) fn observe(&mut self, won: bool, paused: bool) {
        let was_won = std::mem::replace(&mut self.won, won);
        if paused || !won {
            self.pause();
        } else if !was_won {
            let Some(output) = &self.output else {
                self.output = Output::start();
                return;
            };
            // Only this window thread publishes cues. The callback reads the generation.
            let generation = output.signal.load(Relaxed) & !1;
            output.signal.store(generation.wrapping_add(2) | 1, Relaxed);
        }
    }

    pub(crate) fn pause(&self) {
        if let Some(output) = &self.output {
            output.signal.fetch_and(!1, Relaxed);
        }
    }
}

impl Drop for VictoryAudio {
    fn drop(&mut self) {
        self.pause();
    }
}

impl Output {
    fn start() -> Option<Self> {
        let (lifetime, close) = mpsc::channel();
        let signal = Arc::new(AtomicU64::new(1));
        let shared = Arc::clone(&signal);
        std::thread::Builder::new()
            .name("victory-audio".into())
            .spawn(move || {
                let device = cpal::default_host().default_output_device();
                if let Some(_stream) = open_output(device, shared) {
                    let _ = close.recv();
                }
            })
            .ok()?;
        Some(Self {
            signal,
            _lifetime: lifetime,
        })
    }
}

fn open_output(device: Option<cpal::Device>, signal: Arc<AtomicU64>) -> Option<cpal::Stream> {
    let device = device?;
    let supported = device.default_output_config().ok()?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let stream = match format {
        SampleFormat::F32 => output_stream::<f32>(&device, config, signal),
        SampleFormat::F64 => output_stream::<f64>(&device, config, signal),
        SampleFormat::I16 => output_stream::<i16>(&device, config, signal),
        SampleFormat::U16 => output_stream::<u16>(&device, config, signal),
        SampleFormat::I32 => output_stream::<i32>(&device, config, signal),
        SampleFormat::I24 => output_stream::<cpal::I24>(&device, config, signal),
        _ => return None,
    }
    .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn output_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    signal: Arc<AtomicU64>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let mut cue = Cue::new(config.sample_rate);
    device.build_output_stream(
        config,
        move |buffer: &mut [T], _| cue.fill(buffer, channels, signal.load(Relaxed)),
        |_| {},
        Some(Duration::from_secs(1)),
    )
}

struct Cue {
    samples: Vec<f32>,
    signal: u64,
    cursor: usize,
}

impl Cue {
    fn new(rate: u32) -> Self {
        let samples = (0..rate / 4)
            .map(|index| {
                let t = index as f32 / rate as f32;
                let (pitch, elapsed, duration) = if t < 0.105 {
                    (659.25, t, 0.105)
                } else {
                    (880.0, t - 0.105, 0.145)
                };
                let envelope =
                    (elapsed / 0.008).min(1.0) * ((duration - elapsed) / 0.035).clamp(0.0, 1.0);
                0.18 * envelope * (std::f32::consts::TAU * pitch * elapsed).sin()
            })
            .collect();
        Self {
            samples,
            signal: 0,
            cursor: 0,
        }
    }

    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        signal: u64,
    ) {
        if self.signal != signal {
            self.signal = signal;
            self.cursor = 0;
        }
        let active = signal & 1 == 1;
        for frame in output.chunks_mut(channels) {
            let sample = if active {
                self.samples.get(self.cursor).copied().unwrap_or(0.0)
            } else {
                0.0
            };
            frame.fill(T::from_sample(sample));
            if active && self.cursor < self.samples.len() {
                self.cursor += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::{Direction, Game};

    #[test]
    fn emits_once_on_192_with_silence_on_191_pause_and_reset() {
        let mut game = Game::default();
        for (direction, steps) in [
            (Direction::W, 48),
            (Direction::D, 48),
            (Direction::W, 56),
            (Direction::A, 39),
        ] {
            game.advance(direction, steps);
        }
        assert_eq!(game.report("commanded")["step"], 191);
        let (lifetime, _) = mpsc::channel::<()>();
        let signal = Arc::new(AtomicU64::new(0));
        let mut audio = VictoryAudio {
            won: false,
            output: Some(Output {
                signal: Arc::clone(&signal),
                _lifetime: lifetime,
            }),
        };
        let mut cue = Cue::new(48_000);
        let mut pcm = vec![0.0_f32; 24_000];
        audio.observe(game.won(), false);
        cue.fill(&mut pcm, 2, signal.load(Relaxed));
        assert!(pcm.iter().all(|s| *s == 0.0));
        game.advance(Direction::A, 1);
        audio.observe(game.won(), false);
        assert_eq!(game.report("commanded")["step"], 192);
        cue.fill(&mut pcm, 2, signal.load(Relaxed));
        assert!(pcm.iter().any(|s| s.abs() > 0.1));
        audio.observe(game.won(), false);
        cue.fill(&mut pcm, 2, signal.load(Relaxed));
        assert!(pcm.iter().all(|s| *s == 0.0));
        audio.observe(game.won(), true);
        audio.observe(game.won(), false);
        assert_eq!(signal.load(Relaxed) & 1, 0);
        game.reset();
        audio.observe(game.won(), false);
        for (direction, steps) in [
            (Direction::W, 48),
            (Direction::D, 48),
            (Direction::W, 56),
            (Direction::A, 40),
        ] {
            game.advance(direction, steps);
        }
        audio.observe(game.won(), false);
        cue.fill(&mut pcm[..2_400], 2, signal.load(Relaxed));
        assert!(pcm[..2_400].iter().any(|s| s.abs() > 0.1));
        audio.observe(game.won(), true);
        cue.fill(&mut pcm, 2, signal.load(Relaxed));
        assert!(pcm.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn missing_device_does_not_open_an_output() {
        assert!(open_output(None, Arc::new(AtomicU64::new(0))).is_none());
    }
}
