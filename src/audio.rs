pub(crate) mod resources;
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

struct Output {
    signal: Arc<AtomicU64>,
    // Dropping the sender releases the worker and its stream.
    _lifetime: Sender<()>,
}

// A monotonic count allows several triggers between callback invocations.
const PULSE: u64 = 1 << 62;
#[derive(Default)]
pub struct ActionAudio(Option<Output>);
impl ActionAudio {
    pub fn trigger(&mut self) {
        if let Some(output) = &self.0 {
            output.signal.fetch_add(1, Relaxed);
        } else {
            self.0 = Output::with_signal(PULSE | 1);
        }
    }
}

impl Output {
    fn with_signal(initial: u64) -> Option<Self> {
        let (lifetime, close) = mpsc::channel();
        let signal = Arc::new(AtomicU64::new(initial));
        let shared = Arc::clone(&signal);
        std::thread::Builder::new()
            .name("cue-output".into())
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

// The generic click for an action that names no project cue.
struct Cue {
    click: Vec<f32>,
    signal: u64,
    cursor: usize,
    pending: u64,
}

impl Cue {
    fn new(rate: u32) -> Self {
        Self {
            click: (0..rate / 2)
                .map(|i| {
                    let t = i as f32 / rate as f32;
                    0.16 * (-35. * t).exp() * (std::f32::consts::TAU * (130. - 90. * t) * t).sin()
                })
                .collect(),
            signal: 0,
            cursor: 0,
            pending: 0,
        }
    }

    fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        output: &mut [T],
        channels: usize,
        signal: u64,
    ) {
        self.pending += (signal & !PULSE).saturating_sub(self.signal & !PULSE);
        self.signal = signal;
        for frame in output.chunks_mut(channels) {
            let mut sample = 0.;
            if self.pending != 0 {
                sample = self.click[self.cursor];
                self.cursor += 1;
                if self.cursor == self.click.len() {
                    self.cursor = 0;
                    self.pending -= 1;
                }
            }
            frame.fill(T::from_sample(sample));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pulse_batch_is_consumed_once() {
        let mut cue = Cue::new(48000);
        let mut samples = vec![0f32; cue.click.len() * 3];
        cue.fill(&mut samples, 1, PULSE | 2);
        let mut blocks = samples.chunks(cue.click.len());
        assert_eq!(blocks.next().unwrap(), cue.click);
        assert_eq!(blocks.next().unwrap(), cue.click);
        assert!(blocks.next().unwrap().iter().all(|x| *x == 0.));
        cue.fill(&mut samples, 1, PULSE | 2);
        assert!(samples.iter().all(|x| *x == 0.));
    }
    #[test]
    fn missing_device_does_not_open_an_output() {
        assert!(open_output(None, Arc::new(AtomicU64::new(0))).is_none());
    }
}
