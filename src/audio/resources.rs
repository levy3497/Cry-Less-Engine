//! Catalog cues decoded before playback. The callback reads samples through a
//! bounded latest-command mailbox. New cues replace the playing voice.
use super::*;
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    sync::atomic::{
        AtomicBool,
        Ordering::{Acquire, Release},
    },
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CueEntry {
    pub asset: String,
    #[serde(default = "full_volume")]
    pub volume: f32,
}
fn full_volume() -> f32 {
    1.
}

#[derive(Deserialize)]
pub struct Clip {
    pub rate: u32,
    pub samples: Vec<i16>,
}

struct Sound {
    clip: Arc<Clip>,
    volume: f32,
}

pub struct Bank {
    ids: BTreeMap<String, usize>,
    voices: Vec<Sound>,
}

impl Bank {
    pub fn load(
        entries: BTreeMap<String, CueEntry>,
        catalog: &crate::project::Catalog,
    ) -> crate::scene::Result<Arc<Self>> {
        let invalid = || {
            crate::scene::error(
                "invalid_audio",
                "Invalid project cue",
                "Use 1 to 16 named cues with mono PCM WAV and volume 0 to 1",
            )
        };
        if !(1..=16).contains(&entries.len()) {
            return Err(invalid());
        }
        let mut bank = Self {
            ids: BTreeMap::new(),
            voices: Vec::new(),
        };
        let mut decoded = BTreeMap::new();
        for (id, entry) in entries {
            if !crate::runtime::valid_id(&id) || !(0. ..=1.).contains(&entry.volume) {
                return Err(invalid());
            }
            let clip = if let Some(clip) = decoded.get(&entry.asset) {
                Arc::clone(clip)
            } else {
                let asset = catalog.get(&entry.asset).ok_or_else(invalid)?;
                if asset.bytes.len() > 256 * 1024 {
                    return Err(invalid());
                }
                let value = crate::import::inspect(&asset.bytes)
                    .map_err(|_| invalid())?
                    .output;
                if value["format"] != "wav" {
                    return Err(invalid());
                }
                let clip: Clip = serde_json::from_value(value).map_err(|_| invalid())?;
                if !(8000..=48000).contains(&clip.rate)
                    || !(1..=clip.rate as usize * 2).contains(&clip.samples.len())
                {
                    return Err(invalid());
                }
                let clip = Arc::new(clip);
                decoded.insert(entry.asset, Arc::clone(&clip));
                clip
            };
            bank.ids.insert(id, bank.voices.len());
            bank.voices.push(Sound {
                clip,
                volume: entry.volume,
            });
        }
        Ok(Arc::new(bank))
    }
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.ids.keys().map(String::as_str)
    }
    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains_key(id)
    }
}

#[derive(Default)]
pub struct Player {
    output: Option<ResourceOutput>,
    last_tick: u64,
}

struct ResourceOutput {
    output: Output,
    worker: std::thread::JoinHandle<()>,
    failed: Arc<AtomicBool>,
}
impl Player {
    pub fn observe(
        &mut self,
        bank: &Arc<Bank>,
        cue: Option<&(String, u64)>,
        pause: bool,
        reset: bool,
    ) {
        if reset {
            self.last_tick = 0;
        }
        if pause || reset {
            self.silence();
        }
        let Some((name, tick)) = cue else { return };
        if *tick <= self.last_tick || reset {
            return;
        }
        self.last_tick = *tick;
        if pause {
            return;
        }
        let Some(slot) = bank.ids.get(name) else {
            return;
        };
        let command = (tick << 8) | (*slot as u64 + 1);
        if self
            .output
            .as_ref()
            .is_some_and(|output| output.worker.is_finished() || output.failed.load(Acquire))
        {
            self.silence();
        }
        if let Some(output) = &self.output {
            output.output.signal.store(command, Release);
        } else {
            let signal = Arc::new(AtomicU64::new(command));
            let pending = Arc::clone(&signal);
            let bank = Arc::clone(bank);
            let failed = Arc::new(AtomicBool::new(false));
            let stream_failed = Arc::clone(&failed);
            let (lifetime, close) = mpsc::channel();
            if let Ok(worker) = std::thread::Builder::new()
                .name("project-cue-output".into())
                .spawn(move || {
                    let device = cpal::default_host().default_output_device();
                    if let Some(_stream) = open(device, bank, pending, stream_failed) {
                        let _ = close.recv();
                    }
                })
            {
                self.output = Some(ResourceOutput {
                    output: Output {
                        signal,
                        _lifetime: lifetime,
                    },
                    worker,
                    failed,
                });
            }
        }
    }

    pub fn silence(&mut self) {
        if let Some(output) = &self.output {
            output.output.signal.store(0, Release);
        }
        // A fresh stream has fresh callback state, even if a reset and its
        // first cue occur between two callbacks of the previous stream.
        self.output = None;
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.silence();
    }
}

#[derive(Default)]
struct Voice {
    command: u64,
    frame: u64,
}
impl Voice {
    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        rate: u32,
        bank: &Bank,
        command: u64,
    ) {
        if command != self.command {
            self.command = command;
            self.frame = 0;
        }
        let sound = (command as u8)
            .checked_sub(1)
            .and_then(|slot| bank.voices.get(slot as usize));
        for frame in output.chunks_mut(channels) {
            let sample = sound
                .and_then(|sound| {
                    let position =
                        self.frame.saturating_mul(u64::from(sound.clip.rate)) / u64::from(rate);
                    usize::try_from(position)
                        .ok()
                        .and_then(|index| sound.clip.samples.get(index))
                        .map(|&value| f32::from(value) * (sound.volume / 32768.))
                })
                .unwrap_or(0.);
            frame.fill(T::from_sample(sample));
            self.frame = self.frame.saturating_add(1);
        }
    }
}

fn open(
    device: Option<cpal::Device>,
    bank: Arc<Bank>,
    command: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
) -> Option<cpal::Stream> {
    let device = device?;
    let supported = device.default_output_config().ok()?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    if config.channels == 0 || config.sample_rate == 0 {
        return None;
    }
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(&device, config, bank, command, failed),
        SampleFormat::F64 => stream::<f64>(&device, config, bank, command, failed),
        SampleFormat::I16 => stream::<i16>(&device, config, bank, command, failed),
        SampleFormat::U16 => stream::<u16>(&device, config, bank, command, failed),
        SampleFormat::I32 => stream::<i32>(&device, config, bank, command, failed),
        SampleFormat::I24 => stream::<cpal::I24>(&device, config, bank, command, failed),
        _ => return None,
    }
    .ok()?;
    stream.play().ok()?;
    Some(stream)
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    bank: Arc<Bank>,
    command: Arc<AtomicU64>,
    failed: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error> {
    let channels = usize::from(config.channels);
    let rate = config.sample_rate;
    let mut voice = Voice::default();
    device.build_output_stream(
        config,
        move |samples: &mut [T], _| {
            let next = command.load(Acquire);
            voice.fill(samples, channels, rate, &bank, next);
        },
        move |_| failed.store(true, Release),
        Some(Duration::from_secs(1)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_cues_mix_offline_and_silence_clears_the_voice() {
        let samples = [
            include_bytes!("../../examples/projects/cues/assets/rise.wav").as_slice(),
            include_bytes!("../../examples/projects/cues/assets/fall.wav").as_slice(),
        ];
        let bank = Bank {
            ids: BTreeMap::new(),
            voices: samples
                .into_iter()
                .map(|sample| Sound {
                    clip: Arc::new(
                        serde_json::from_value(crate::import::decode_fixture(sample).output)
                            .unwrap(),
                    ),
                    volume: 0.5,
                })
                .collect(),
        };
        let mut voice = Voice::default();
        let mut first = [0.0f32; 1200];
        let mut second = first;
        voice.fill(&mut first, 1, 8000, &bank, (1 << 8) | 1);
        assert!(first.iter().any(|value| value.abs() > 0.1));
        voice.fill(&mut second, 1, 8000, &bank, (1 << 8) | 1);
        assert_eq!(second, [0.; 1200], "same command restarted cue");
        voice.fill(&mut second, 1, 8000, &bank, (2 << 8) | 2);
        assert!(second.iter().any(|value| value.abs() > 0.1));
        assert_ne!(first, second);
        voice.fill(&mut second, 1, 8000, &bank, 0);
        assert_eq!(second, [0.; 1200]);
        assert!(
            open(
                None,
                Arc::new(bank),
                Arc::new(AtomicU64::new(1)),
                Arc::new(AtomicBool::new(false))
            )
            .is_none()
        );
    }
}
