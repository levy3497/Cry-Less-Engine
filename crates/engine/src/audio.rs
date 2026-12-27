//! Sounds. The game only records what should play; the window makes it audible.
//! Without a window, or without a sound device, everything else works the same.

use crate::World;
use glam::Vec3;
use kira::backend::{Backend, DefaultBackend};
use kira::effect::filter::{FilterBuilder, FilterHandle};
use kira::effect::reverb::{ReverbBuilder, ReverbHandle};
use kira::sound::FromFileError;
use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::sound::streaming::{StreamingSoundData, StreamingSoundHandle};
use kira::track::{TrackBuilder, TrackHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, Mix, Tween};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// A sound this far from the camera, in metres, has half its volume.
const HALF_VOLUME_AT: f32 = 10.0;
/// Finished sounds that `describe` still lists.
const RECENT: usize = 16;
const MAX_LISTED: usize = 32;

/// How to play a loaded sound. Get one from `World::load_sound` and change what
/// differs: `w.play(Sound { looped: true, volume: 0.4, ..music })`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    pub asset: usize,
    /// From 0 to 1.
    pub volume: f32,
    /// Repeats until `World::stop`.
    pub looped: bool,
    /// Where it comes from: farther is quieter, and the camera decides the side.
    /// `None` sounds the same everywhere.
    pub at: Option<[f32; 3]>,
    /// How fast it plays, which also raises or lowers its pitch: 1 as recorded,
    /// 2 an octave up in half the time. From 0.05 to 8.
    #[serde(default = "as_recorded")]
    pub speed: f32,
    /// The bus it goes through, for `World::set_bus`. 0 is straight to the mix.
    #[serde(default)]
    pub bus: u8,
    /// A saved game brings it back where it was, loop or not: music keeps its
    /// bar and a tail is not cut. Off, loops start over and the rest is not kept.
    #[serde(default)]
    pub resume: bool,
    /// Plays while the game is paused, even if started then: the sounds of a
    /// pause menu, or music that goes on. Off, it waits for the pause to end.
    #[serde(default)]
    pub through_pause: bool,
}

fn as_recorded() -> f32 {
    1.0
}

fn rate(speed: f32) -> f32 {
    if speed.is_finite() {
        speed.clamp(0.05, 8.0)
    } else {
        1.0
    }
}

/// What a bus does to every sound on it. All zero changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bus {
    /// Cuts what is higher than this, in hertz, as under water or behind a
    /// wall. 0 is off.
    pub low_pass: f32,
    /// The echo of a room, from 0, none, to 1, only the echo.
    pub reverb: f32,
}

/// One sound that was started, numbered in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Voice(pub u64);

/// Saved as it is.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Started {
    voice: Voice,
    sound: Sound,
    tick: u64,
    ended: Option<u64>,
    stopped: bool,
    /// Steps that passed while the game was paused. A loop never needs it.
    #[serde(skip)]
    waited: u64,
    /// Steps of the sound heard beyond the ones that passed, by its speed.
    #[serde(skip)]
    extra: f64,
    /// Where in the sound it began, in steps: above 0 after a load of one that
    /// resumes.
    #[serde(default)]
    from: f64,
}

impl Started {
    /// How far into the sound it is, in steps.
    fn position(&self, tick: u64) -> f64 {
        self.from + (tick - self.tick - self.waited) as f64 + self.extra
    }
}

impl Sound {
    pub(crate) fn new(asset: usize) -> Self {
        Self {
            asset,
            volume: 1.0,
            looped: false,
            at: None,
            speed: 1.0,
            bus: 0,
            resume: false,
            through_pause: false,
        }
    }
}

/// Longer than this is music or ambience: kept as the file and decoded as it plays.
const LONG: std::time::Duration = std::time::Duration::from_secs(10);

/// A loaded sound.
#[derive(Debug)]
pub(crate) enum Clip {
    Whole(Box<StaticSoundData>),
    Long {
        file: Arc<[u8]>,
        /// As the whole of it decoded to, so that it ends at the same step.
        lasts: std::time::Duration,
    },
}

impl Clip {
    pub(crate) fn duration(&self) -> std::time::Duration {
        match self {
            Clip::Whole(data) => data.duration(),
            Clip::Long { lasts, .. } => *lasts,
        }
    }

    fn bytes(&self) -> usize {
        match self {
            // Two numbers of four bytes a frame.
            Clip::Whole(data) => std::mem::size_of_val(&data.frames[..]),
            Clip::Long { file, .. } => file.len(),
        }
    }
}

/// One sound being heard.
enum Handle {
    Whole(StaticSoundHandle),
    Long(StreamingSoundHandle<FromFileError>),
}

/// The same call on either kind of handle.
macro_rules! both {
    ($handle:expr, $h:ident => $call:expr) => {
        match $handle {
            Handle::Whole($h) => $call,
            Handle::Long($h) => $call,
        }
    };
}

#[derive(Default)]
pub(crate) struct Audio {
    /// None while its file is loading, or after it was unloaded.
    sounds: Vec<Option<Clip>>,
    /// The names tests know them by.
    names: BTreeMap<String, usize>,
    /// Everything playing, and the last few that ended.
    started: Vec<Started>,
    last: u64,
    /// How many times a saved game replaced what plays.
    loads: u64,
    /// None until the game sets it: the full volume.
    master: Option<f32>,
    /// Only the buses the game has set.
    buses: BTreeMap<u8, Bus>,
}

impl Audio {
    /// What a save keeps: the last voice number, the loops playing and what
    /// else resumes.
    pub(crate) fn saved(&self, tick: u64) -> (u64, Vec<Started>) {
        let kept = self.started.iter();
        let kept = kept.filter(|s| (s.sound.looped || s.sound.resume) && s.ended.is_none());
        let kept = kept.map(|s| {
            let mut s = s.clone();
            if s.sound.resume {
                (s.from, s.tick) = (s.position(tick), tick);
            }
            s
        });
        (self.last, kept.collect())
    }

    pub(crate) fn buses(&self) -> BTreeMap<u8, Bus> {
        self.buses.clone()
    }

    pub(crate) fn name(&mut self, asset: usize, name: &str) {
        self.names.insert(name.into(), asset);
    }

    #[track_caller]
    pub(crate) fn named(&self, name: &str) -> usize {
        let found = self.names.get(name).copied();
        let known: Vec<&String> = self.names.keys().collect();
        found.unwrap_or_else(|| panic!("there is no sound named `{name}`; there are {known:?}"))
    }

    pub(crate) fn voices(&self) -> impl Iterator<Item = (u64, usize)> {
        self.started.iter().map(|s| (s.voice.0, s.sound.asset))
    }

    pub(crate) fn last(&self) -> u64 {
        self.last
    }

    pub(crate) fn loads(&self) -> u64 {
        self.loads
    }

    pub(crate) fn has(&self, music: &[Started]) -> bool {
        music.iter().all(|s| self.loaded(s.sound.asset))
    }

    pub(crate) fn loaded(&self, asset: usize) -> bool {
        self.sounds.get(asset).is_some_and(Option::is_some)
    }

    /// A place for a sound that comes later.
    pub(crate) fn reserve(&mut self) -> usize {
        self.sounds.push(None);
        self.sounds.len() - 1
    }

    pub(crate) fn put(&mut self, asset: usize, data: Clip) {
        self.sounds[asset] = Some(data);
    }

    /// What the loaded sounds take in memory.
    pub(crate) fn bytes(&self) -> usize {
        self.sounds.iter().flatten().map(Clip::bytes).sum()
    }

    pub(crate) fn unload(&mut self, asset: usize) {
        if let Some(slot) = self.sounds.get_mut(asset) {
            *slot = None;
            self.started.retain(|s| s.sound.asset != asset);
        }
    }

    /// Plays only these, loops from their beginning unless they resume. Voices keep their numbers, so one
    /// kept in a component is still the same music.
    pub(crate) fn restore(&mut self, (last, music): (u64, Vec<Started>), buses: BTreeMap<u8, Bus>) {
        (self.last, self.started, self.buses) = (last, music, buses);
        self.loads += 1;
    }

    /// Takes the place of `step` while the game is paused.
    pub(crate) fn wait(&mut self, tick: u64) {
        self.advance(tick, true);
    }

    /// Ends sounds by their length in steps, so no device is needed to know it.
    pub(crate) fn step(&mut self, tick: u64) {
        self.advance(tick, false);
    }

    fn advance(&mut self, tick: u64, paused: bool) {
        for s in &mut self.started {
            if paused && !s.sound.through_pause {
                s.waited += 1;
                continue;
            }
            let Some(data) = &self.sounds[s.sound.asset] else {
                continue;
            };
            let steps = (data.duration().as_secs_f64() * 60.0).ceil() as u64;
            if s.ended.is_some() {
                continue;
            }
            s.extra += f64::from(rate(s.sound.speed)) - 1.0;
            if !s.sound.looped && s.position(tick) >= steps as f64 {
                s.ended = Some(tick);
            }
        }
        let ended = self.started.iter().filter(|s| s.ended.is_some()).count();
        let mut extra = ended.saturating_sub(RECENT);
        self.started.retain(|s| {
            let forget = s.ended.is_some() && extra > 0;
            extra -= usize::from(forget);
            !forget
        });
    }

    fn playing(&mut self, voice: Voice) -> Option<&mut Started> {
        self.started
            .iter_mut()
            .find(|s| s.voice == voice && s.ended.is_none())
    }
}

pub(crate) fn load(bytes: impl AsRef<[u8]> + Send + Sync + 'static) -> Result<Clip, String> {
    let file: Arc<[u8]> = bytes.as_ref().into();
    let data = StaticSoundData::from_cursor(std::io::Cursor::new(bytes))
        .map_err(|e| format!("{e}; use WAV (PCM) or OGG Vorbis"))?;
    if data.frames.is_empty() || data.sample_rate == 0 {
        return Err("it has no samples".into());
    }
    let lasts = data.duration();
    // What cannot be read in pieces stays whole.
    let streams = || StreamingSoundData::from_cursor(std::io::Cursor::new(file.clone())).is_ok();
    Ok(match lasts > LONG && streams() {
        true => Clip::Long { file, lasts },
        false => Clip::Whole(Box::new(data)),
    })
}

impl World {
    /// Loads a WAV or OGG file, normally `include_bytes!("../resources/door.wav")`.
    #[track_caller]
    pub fn load_sound(&mut self, file: impl AsRef<[u8]> + Send + Sync + 'static) -> Sound {
        match load(file) {
            Ok(data) => self.parts.audio.sounds.push(Some(data)),
            Err(error) => panic!("cannot load the sound: {error}"),
        }
        Sound::new(self.parts.audio.sounds.len() - 1)
    }

    /// A sound made by the game's own code: numbers from -1 to 1, `rate` of them a
    /// second for each channel, one (mono) or two (left then right, in turn). For
    /// what no file has: a tone by a rule, a motor to speed up and down, noise, a
    /// voice put together. Like `load_sound` in all else: make them in `setup`, in
    /// the same order every time.
    #[track_caller]
    pub fn add_sound(&mut self, rate: u32, channels: u16, samples: &[f32]) -> Sound {
        self.load_sound(wav(rate, channels, samples))
    }

    /// The name `Play::played` and `Play::playing` know a sound by. A sound of
    /// `sound_file` already goes by the name of its file.
    pub fn name_sound(&mut self, sound: &Sound, name: &str) {
        self.parts.audio.name(sound.asset, name);
    }

    /// Starts a sound, over any others. Keep the voice to change or stop it.
    #[track_caller]
    pub fn play(&mut self, sound: Sound) -> Voice {
        assert!(
            self.parts.audio.loaded(sound.asset),
            "the sound is not loaded; call finish_loading first"
        );
        self.parts.audio.last += 1;
        let voice = Voice(self.parts.audio.last);
        self.parts.audio.started.push(Started {
            voice,
            sound,
            tick: self.tick,
            ended: None,
            stopped: false,
            waited: 0,
            extra: 0.0,
            from: 0.0,
        });
        voice
    }

    /// False when the sound had already ended, as in the two functions below.
    pub fn stop(&mut self, voice: Voice) -> bool {
        let tick = self.tick;
        let found = self.parts.audio.playing(voice);
        found
            .map(|s| (s.ended, s.stopped) = (Some(tick), true))
            .is_some()
    }

    pub fn set_volume(&mut self, voice: Voice, volume: f32) -> bool {
        let found = self.parts.audio.playing(voice);
        found.map(|s| s.sound.volume = volume).is_some()
    }

    /// Changes how fast a sound that is playing goes, and so its pitch.
    pub fn set_speed(&mut self, voice: Voice, speed: f32) -> bool {
        let found = self.parts.audio.playing(voice);
        found.map(|s| s.sound.speed = speed).is_some()
    }

    /// Changes what a bus does, also to what is already playing on it. A sound
    /// joins a bus by `Sound::bus` when it starts; 0 is the mix itself and
    /// cannot be changed.
    #[track_caller]
    pub fn set_bus(&mut self, bus: u8, effects: Bus) {
        assert!(
            bus != 0,
            "bus 0 is the mix itself; put the sound on bus 1 or more"
        );
        self.parts.audio.buses.insert(bus, effects);
    }

    /// The volume of the whole game, from 0 to 1, over the one of each sound.
    pub fn set_master_volume(&mut self, volume: f32) {
        self.parts.audio.master = Some(volume.clamp(0.0, 1.0));
    }

    pub fn master_volume(&self) -> f32 {
        self.parts.audio.master.unwrap_or(1.0)
    }

    /// Moves where a sound comes from, to follow an object.
    pub fn move_sound(&mut self, voice: Voice, at: [f32; 3]) -> bool {
        let found = self.parts.audio.playing(voice);
        found.map(|s| s.sound.at = Some(at)).is_some()
    }

    /// Volume at the camera, and side from -1 (left) to 1 (right).
    fn heard(&self, sound: &Sound) -> (f32, f32) {
        let volume = sound.volume.clamp(0.0, 1.0) * self.master_volume();
        let (gain, side) = match sound.at {
            None => (volume, 0.0),
            Some(at) => {
                let eye = Vec3::from(self.camera.eye);
                let [right, ..] = self.camera.basis();
                let to = Vec3::from(at) - eye;
                let far = to.length() / HALF_VOLUME_AT;
                let side = to.normalize_or_zero().dot(right).clamp(-1.0, 1.0);
                (volume / (1.0 + far * far), side)
            }
        };
        // Not a number would silence every other sound in the mix.
        if gain.is_finite() && side.is_finite() {
            (gain, side)
        } else {
            (0.0, 0.0)
        }
    }

    /// What plays now, then what ended lately, and how many there are in all.
    pub(crate) fn sounds(&self) -> (Vec<Value>, usize) {
        let mut all: Vec<&Started> = self.parts.audio.started.iter().collect();
        all.sort_by_key(|s| s.ended.is_some());
        let round = |v: f32| (f64::from(v) * 100.0).round() / 100.0;
        let list = all.iter().take(MAX_LISTED).map(|s| {
            let mut entry = json!({
                "voice": s.voice,
                "sound": s.sound.asset,
                "looped": s.sound.looped,
                "started": s.tick,
            });
            if let Some(tick) = s.ended {
                entry["ended"] = json!(tick);
            } else {
                let (gain, side) = self.heard(&s.sound);
                entry["volume"] = json!(round(gain));
                entry["side"] = json!(round(side));
            }
            if s.sound.speed != 1.0 {
                entry["speed"] = json!(round(rate(s.sound.speed)));
            }
            if s.sound.bus != 0 {
                let bus = self.parts.audio.buses.get(&s.sound.bus);
                let bus = bus.copied().unwrap_or_default();
                entry["bus"] = json!(s.sound.bus);
                entry["low_pass"] = json!(round(bus.low_pass));
                entry["reverb"] = json!(round(bus.reverb));
            }
            entry
        });
        (list.collect(), all.len())
    }
}

/// A bus being heard.
struct Track {
    track: TrackHandle,
    filter: FilterHandle,
    reverb: ReverbHandle,
}

impl Track {
    fn open<B: Backend>(manager: &mut AudioManager<B>) -> Option<Self> {
        let mut builder = TrackBuilder::new().sound_capacity(128);
        let filter = builder.add_effect(FilterBuilder::new().mix(Mix::DRY));
        let reverb = builder.add_effect(ReverbBuilder::new().mix(Mix::DRY));
        let track = manager.add_sub_track(builder).ok()?;
        Some(Self {
            track,
            filter,
            reverb,
        })
    }

    fn set(&mut self, bus: Bus) {
        let cut = f64::from(bus.low_pass);
        if cut > 0.0 {
            self.filter
                .set_cutoff(cut.clamp(20.0, 20_000.0), Tween::default());
            self.filter.set_mix(Mix::WET, Tween::default());
        } else {
            self.filter.set_mix(Mix::DRY, Tween::default());
        }
        // Written this way, what is not a number is none.
        let echo = if bus.reverb > 0.0 {
            bus.reverb.min(1.0)
        } else {
            0.0
        };
        self.reverb.set_mix(Mix(echo), Tween::default());
    }
}

/// Plays what the world asks for. Only the window has one.
pub(crate) struct Speakers<B: Backend = DefaultBackend> {
    manager: Option<AudioManager<B>>,
    voices: BTreeMap<Voice, Handle>,
    /// One track for each bus that has had a sound.
    buses: BTreeMap<u8, Track>,
    last: Voice,
    /// Started during a pause, so after `last`: not to be started again.
    early: BTreeSet<Voice>,
    loads: u64,
    paused: bool,
}

impl<B: Backend<Settings: Default>> Speakers<B> {
    pub(crate) fn open() -> Self {
        let manager = AudioManager::new(AudioManagerSettings::default()).ok();
        if manager.is_none() {
            eprintln!("no sound device: playing without sound");
        }
        Self {
            manager,
            voices: BTreeMap::new(),
            buses: BTreeMap::new(),
            last: Voice(0),
            early: BTreeSet::new(),
            loads: 0,
            paused: false,
        }
    }

    /// Call after the steps of each frame. It never changes the world.
    pub(crate) fn follow(&mut self, world: &World) {
        let Some(manager) = &mut self.manager else {
            return;
        };
        let started = &world.parts.audio.started;
        if self.loads != world.parts.audio.loads {
            // The numbers may now belong to other sounds.
            for handle in self.voices.values_mut() {
                both!(handle, h => h.stop(Tween::default()));
            }
            self.voices.clear();
            self.early.clear();
            (self.last, self.loads) = (Voice(0), world.parts.audio.loads);
        }
        // Only when it changes: asking again would restart the fade.
        if self.paused != world.paused {
            self.paused = world.paused;
            for (voice, handle) in &mut self.voices {
                let now = started.iter().find(|s| s.voice == *voice);
                if now.is_some_and(|s| s.sound.through_pause) {
                    continue;
                }
                if self.paused {
                    both!(handle, h => h.pause(Tween::default()));
                } else {
                    both!(handle, h => h.resume(Tween::default()));
                }
            }
        }
        self.voices.retain(|voice, handle| {
            let now = started.iter().find(|s| s.voice == *voice);
            if now.is_none_or(|s| s.stopped) {
                both!(handle, h => h.stop(Tween::default()));
            }
            // One that ended by itself keeps its last samples.
            now.is_some_and(|s| s.ended.is_none())
        });
        let effects = &world.parts.audio.buses;
        for (number, track) in &mut self.buses {
            track.set(effects.get(number).copied().unwrap_or_default());
        }
        for s in started {
            let (gain, side) = world.heard(&s.sound);
            let level = Decibels((20.0 * gain.log10()).max(Decibels::SILENCE.0));
            if let Some(handle) = self.voices.get_mut(&s.voice) {
                both!(handle, h => h.set_volume(level, Tween::default()));
                both!(handle, h => h.set_panning(side, Tween::default()));
                let speed = f64::from(rate(s.sound.speed));
                both!(handle, h => h.set_playback_rate(speed, Tween::default()));
            } else if s.voice > self.last
                && !s.stopped
                && (!self.paused || s.sound.through_pause)
                && !self.early.contains(&s.voice)
            {
                let Some(clip) = &world.parts.audio.sounds[s.sound.asset] else {
                    continue;
                };
                // Fails only with more than 128 at once; the newest is then not heard.
                let number = s.sound.bus;
                if number != 0
                    && !self.buses.contains_key(&number)
                    && let Some(mut track) = Track::open(manager)
                {
                    track.set(effects.get(&number).copied().unwrap_or_default());
                    self.buses.insert(number, track);
                }
                let speed = f64::from(rate(s.sound.speed));
                let mut at = s.from / 60.0;
                if s.sound.looped {
                    at %= clip.duration().as_secs_f64();
                }
                let bus = self.buses.get_mut(&number);
                let handle = match clip {
                    Clip::Whole(data) => {
                        let mut data = data.as_ref().clone().volume(level).panning(side);
                        data = data.playback_rate(speed).start_position(at);
                        if s.sound.looped {
                            data = data.loop_region(..);
                        }
                        match bus {
                            Some(b) => b.track.play(data).ok(),
                            None => manager.play(data).ok(),
                        }
                        .map(Handle::Whole)
                    }
                    Clip::Long { file, .. } => {
                        let file = std::io::Cursor::new(file.clone());
                        StreamingSoundData::from_cursor(file).ok().and_then(|data| {
                            let mut data = data.volume(level).panning(side);
                            data = data.playback_rate(speed).start_position(at);
                            if s.sound.looped {
                                data = data.loop_region(..);
                            }
                            match bus {
                                Some(b) => b.track.play(data).ok(),
                                None => manager.play(data).ok(),
                            }
                            .map(Handle::Long)
                        })
                    }
                };
                if let Some(handle) = handle {
                    self.voices.insert(s.voice, handle);
                    if self.paused {
                        self.early.insert(s.voice);
                    }
                }
            }
        }
        // What starts during a pause is still to be played.
        if !self.paused {
            self.last = Voice(world.parts.audio.last);
            self.early.clear();
        }
    }
}

/// The samples as a WAV file in memory, 16 bits each, for the same way in as a file.
fn wav(rate: u32, channels: u16, samples: &[f32]) -> Vec<u8> {
    let data = samples.len() as u32 * 2;
    let block = channels * 2;
    let mut file = Vec::with_capacity(44 + data as usize);
    file.extend(b"RIFF");
    file.extend((36 + data).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    // Plain integers.
    file.extend(1u16.to_le_bytes());
    file.extend(channels.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend((rate * u32::from(block)).to_le_bytes());
    file.extend(block.to_le_bytes());
    file.extend(16u16.to_le_bytes());
    file.extend(b"data");
    file.extend(data.to_le_bytes());
    for &v in samples {
        file.extend(((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Game, Name, Pos};
    use kira::backend::Renderer;

    const RISE: &[u8] = include_bytes!("../fixtures/rise.wav");
    const FALL: &[u8] = include_bytes!("../fixtures/fall.ogg");
    const RATE: u32 = 48_000;

    /// Keeps the mix in memory instead of sending it to a device.
    struct Memory(Option<Renderer>);

    impl Backend for Memory {
        type Settings = ();
        type Error = ();
        fn setup(_: (), _: usize) -> Result<(Self, u32), ()> {
            Ok((Self(None), RATE))
        }
        fn start(&mut self, renderer: Renderer) -> Result<(), ()> {
            self.0 = Some(renderer);
            Ok(())
        }
    }

    struct Missing;

    impl Backend for Missing {
        type Settings = ();
        type Error = ();
        fn setup(_: (), _: usize) -> Result<(Self, u32), ()> {
            Err(())
        }
        fn start(&mut self, _: Renderer) -> Result<(), ()> {
            Err(())
        }
    }

    /// Loudness of the left and right speakers over the next 40 ms.
    fn listen(speakers: &mut Speakers<Memory>, world: &World) -> [f32; 2] {
        speakers.follow(world);
        let renderer = speakers.manager.as_mut().unwrap().backend_mut();
        let renderer = renderer.0.as_mut().unwrap();
        let mut sum = [0.0; 2];
        // The first half lets volume changes and stops settle.
        for part in 0..2 {
            let mut mix = vec![0.0; RATE as usize / 50 * 2];
            for block in mix.chunks_mut(256) {
                renderer.on_start_processing();
                renderer.process(block, 2);
            }
            if part == 1 {
                for frame in mix.as_chunks::<2>().0 {
                    sum[0] += frame[0] * frame[0];
                    sum[1] += frame[1] * frame[1];
                }
            }
        }
        sum.map(|s| (s / (RATE as f32 / 50.0)).sqrt())
    }

    /// A camera at the origin looking along -Z, so that right is +X.
    fn world() -> World {
        let mut w = World::default();
        w.camera.eye = [0.0; 3];
        w.camera.target = [0.0, 0.0, -1.0];
        w
    }

    fn advance(w: &mut World, steps: u64) {
        for _ in 0..steps {
            w.tick += 1;
            w.parts.audio.step(w.tick);
        }
    }

    #[test]
    fn wav_and_ogg_load_and_other_files_say_why() {
        for file in [RISE, FALL] {
            let seconds = load(file).unwrap().duration().as_secs_f64();
            assert!((0.04..0.2).contains(&seconds), "{seconds}");
        }
        assert!(load(b"not a sound").unwrap_err().contains("WAV"));
        // A valid header with nothing after it.
        let empty: &[u8] = b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\0\0\0";
        assert!(load(empty).is_err());
    }

    #[test]
    fn one_shots_end_by_themselves_and_loops_when_stopped() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let once = w.play(rise);
        let music = w.play(Sound {
            looped: true,
            ..rise
        });
        advance(&mut w, 2);
        assert!(w.sounds().0.iter().all(|s| s.get("ended").is_none()));
        advance(&mut w, 60);
        let (list, _) = w.sounds();
        assert_eq!(list[0]["voice"], json!(music), "playing comes first");
        assert_eq!(list[1]["voice"], json!(once));
        assert_eq!(
            (&list[1]["started"], &list[1]["ended"]),
            (&json!(0), &json!(9))
        );
        assert!(!w.stop(once) && !w.set_volume(once, 1.0) && !w.move_sound(once, [0.0; 3]));
        assert!(w.stop(music));
        assert_eq!(w.sounds().0[1]["ended"], 62);
    }

    #[test]
    fn distance_side_and_volume_are_told_as_text() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let voice = w.play(Sound {
            looped: true,
            volume: 0.5,
            ..rise
        });
        let heard = |w: &World| {
            let entry = &w.sounds().0[0];
            [&entry["volume"], &entry["side"]].map(|v| v.as_f64().unwrap())
        };
        assert_eq!(heard(&w), [0.5, 0.0]);
        for (at, expected) in [
            ([10.0, 0.0, 0.0], [0.25, 1.0]),
            ([-10.0, 0.0, 0.0], [0.25, -1.0]),
            ([0.0, 0.0, -30.0], [0.05, 0.0]),
            ([0.0; 3], [0.5, 0.0]),
            ([f32::NAN, 0.0, 0.0], [0.0, 0.0]),
        ] {
            assert!(w.move_sound(voice, at));
            assert_eq!(heard(&w), expected, "{at:?}");
        }
        // Turning the camera around swaps the sides.
        w.move_sound(voice, [10.0, 0.0, 0.0]);
        w.camera.target = [0.0, 0.0, 1.0];
        assert_eq!(heard(&w), [0.25, -1.0]);
        w.set_volume(voice, 9.0);
        assert_eq!(heard(&w)[0], 0.5, "volume stops at 1");
    }

    #[test]
    fn a_camera_looking_straight_down_still_has_sides() {
        let mut w = world();
        let sound = Sound {
            at: Some([3.0, 0.0, 0.0]),
            ..w.load_sound(RISE)
        };
        w.camera.target = [0.0, -1.0, 0.0];
        assert!(w.heard(&sound).1 < -0.9);
        w.camera.target = [0.0, 1.0, 0.0];
        assert!(w.heard(&sound).1 > 0.9);
    }

    /// A square wave of one tone, mono, 8000 samples a second.
    fn square(hertz: u32, samples: u32) -> Vec<u8> {
        let data: Vec<u8> = (0..samples)
            .flat_map(|i| {
                let high = (i * hertz * 2 / 8000).is_multiple_of(2);
                (if high { 8000i16 } else { -8000 }).to_le_bytes()
            })
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + data.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([8000u32, 16000].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend(b"data");
        wav.extend((data.len() as u32).to_le_bytes());
        wav.extend(data);
        wav
    }

    #[test]
    fn a_bus_muffles_and_echoes_what_is_already_playing() {
        let mut w = world();
        let high = w.load_sound(square(2000, 4000));
        let mut speakers = Speakers::<Memory>::open();
        w.play(Sound {
            looped: true,
            bus: 1,
            ..high
        });
        let clear = listen(&mut speakers, &w)[0];
        assert!(clear > 0.01);
        w.set_bus(
            1,
            Bus {
                low_pass: 100.0,
                ..Bus::default()
            },
        );
        let muffled = listen(&mut speakers, &w)[0];
        assert!(muffled < clear * 0.1, "{muffled} {clear}");
        assert_eq!(w.sounds().0[0]["low_pass"], 100.0);
        assert_eq!(speakers.voices.len(), 1, "the same voice, not a new one");
        w.set_bus(1, Bus::default());
        assert!(listen(&mut speakers, &w)[0] > clear * 0.8);

        // The echo goes on after the sound is stopped.
        let echo_after = |reverb| {
            let mut w = world();
            let high = w.load_sound(square(500, 4000));
            let mut speakers = Speakers::<Memory>::open();
            w.set_bus(
                2,
                Bus {
                    reverb,
                    ..Bus::default()
                },
            );
            let voice = w.play(Sound {
                looped: true,
                bus: 2,
                ..high
            });
            for _ in 0..10 {
                listen(&mut speakers, &w);
            }
            w.stop(voice);
            listen(&mut speakers, &w)[0]
        };
        assert_eq!(echo_after(0.0), 0.0);
        assert!(echo_after(0.8) > 0.001);
    }

    #[test]
    fn speed_shortens_a_sound_also_while_it_plays() {
        // One second.
        let ended = |start: f32, later: Option<f32>| {
            let mut w = world();
            let tone = w.load_sound(square(500, 8000));
            let voice = w.play(Sound {
                speed: start,
                ..tone
            });
            advance(&mut w, 30);
            if let Some(speed) = later {
                assert!(w.set_speed(voice, speed));
            }
            advance(&mut w, 150);
            w.sounds().0[0]["ended"].as_u64().unwrap()
        };
        assert_eq!(ended(1.0, None), 60);
        assert_eq!(ended(2.0, None), 30);
        assert_eq!(ended(0.5, None), 120);
        assert_eq!(ended(1.0, Some(3.0)), 40);
        // What is not a number plays as recorded.
        assert_eq!(ended(f32::NAN, None), 60);
    }

    #[test]
    fn a_sound_that_resumes_comes_back_where_it_was() {
        // Half a second of silence, then half a second of tone.
        let mut wav = square(500, 8000);
        wav[44..44 + 8000].fill(0);
        let after_load = |looped, resume| {
            let mut w = world();
            let sound = w.load_sound(wav.clone());
            let voice = w.play(Sound {
                looped,
                resume,
                ..sound
            });
            advance(&mut w, 40);
            let saved = w.parts.audio.saved(w.tick);
            w.parts.audio.restore(saved, BTreeMap::new());
            let heard = listen(&mut Speakers::<Memory>::open(), &w)[0] > 0.01;
            advance(&mut w, 19);
            let still = w.parts.audio.playing(voice).is_some();
            advance(&mut w, 1);
            (heard, still, w.parts.audio.playing(voice).is_some())
        };
        assert_eq!(after_load(false, true), (true, true, false));
        assert_eq!(after_load(true, true), (true, true, true));
        // As before: a loop starts over and a short sound is gone.
        assert_eq!(after_load(true, false), (false, true, true));
        assert_eq!(after_load(false, false), (false, false, false));
    }

    #[test]
    fn a_long_sound_is_kept_as_its_file_and_still_heard() {
        // Twelve seconds of a square wave: 8000 samples a second, one of 16 bits.
        let samples: Vec<u8> = (0..96_000i32)
            .flat_map(|i| (if i / 20 % 2 == 0 { 8000i16 } else { -8000 }).to_le_bytes())
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([8000u32, 16000].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        let size = wav.len();
        let mut w = world();
        let music = w.load_sound(wav);
        assert_eq!(w.parts.audio.bytes(), size);
        let mut speakers = Speakers::<Memory>::open();
        w.play(music);
        // It is read in another thread.
        let heard = (0..200).any(|_| {
            std::thread::sleep(std::time::Duration::from_millis(5));
            listen(&mut speakers, &w)[0] > 0.01
        });
        assert!(heard);
    }

    #[test]
    fn the_speakers_follow_the_world() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let fall = w.load_sound(FALL);
        let mut speakers = Speakers::<Memory>::open();
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);

        let music = w.play(Sound {
            looped: true,
            ..rise
        });
        let [left, right] = listen(&mut speakers, &w);
        assert!(left > 0.01 && (left - right).abs() < 0.001);
        // Longer than the file: only a loop is still there.
        for _ in 0..5 {
            assert!(listen(&mut speakers, &w)[0] > 0.01);
        }
        let second = w.play(Sound {
            looped: true,
            ..fall
        });
        let both = listen(&mut speakers, &w)[0];
        assert!(both > left * 1.1, "{both} over {left}");
        assert_eq!(speakers.voices.len(), 2);
        w.stop(second);

        w.move_sound(music, [3.0, 0.0, 0.0]);
        let [l, near] = listen(&mut speakers, &w);
        assert!(l < 0.001 && near > 0.01, "{l} {near}");
        w.move_sound(music, [30.0, 0.0, 0.0]);
        let far = listen(&mut speakers, &w)[1];
        assert!(far > 0.0 && far < near * 0.3, "{far} {near}");
        w.set_volume(music, 0.0);
        assert!(listen(&mut speakers, &w)[1] < 0.001);

        w.set_volume(music, 1.0);
        assert!(listen(&mut speakers, &w)[1] > 0.0);
        w.stop(music);
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);
        assert!(speakers.voices.is_empty());

        // Too short to be seen playing by any frame, and heard only once.
        w.play(rise);
        advance(&mut w, 60);
        assert!(listen(&mut speakers, &w)[0] > 0.01);
        for _ in 0..3 {
            listen(&mut speakers, &w);
        }
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);
    }

    #[test]
    fn the_master_volume_is_over_every_sound() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let mut speakers = Speakers::<Memory>::open();
        w.play(Sound {
            looped: true,
            volume: 0.5,
            ..rise
        });
        let full = listen(&mut speakers, &w)[0];
        w.set_master_volume(0.5);
        assert_eq!(w.sounds().0[0]["volume"], 0.25);
        let half = listen(&mut speakers, &w)[0];
        assert!(half > full * 0.3 && half < full * 0.7, "{half} {full}");
        w.set_master_volume(-1.0);
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);
        w.set_master_volume(7.0);
        assert_eq!(w.master_volume(), 1.0);
    }

    #[test]
    fn a_pause_holds_sounds_and_the_ones_started_in_it() {
        let mut g = Game::new();
        let w = &mut g.world;
        let rise = w.load_sound(RISE);
        w.play(rise);
        let music = w.play(Sound {
            looped: true,
            ..rise
        });
        let mut speakers = Speakers::<Memory>::open();
        assert!(listen(&mut speakers, w)[0] > 0.01);
        w.pause(true);
        w.play(rise);
        listen(&mut speakers, w);
        // Many times longer than the file.
        for _ in 0..60 {
            g.step();
            assert_eq!(listen(&mut speakers, &g.world), [0.0; 2]);
        }
        let ended = |g: &Game| {
            let (list, _) = g.world.sounds();
            list.iter().filter(|s| s.get("ended").is_some()).count()
        };
        assert_eq!(ended(&g), 0);

        g.world.stop(music);
        g.world.pause(false);
        assert!(listen(&mut speakers, &g.world)[0] > 0.01);
        assert_eq!(speakers.voices.len(), 2);
        for _ in 0..8 {
            g.step();
        }
        assert_eq!(ended(&g), 1, "only the music, by hand");
        g.step();
        assert_eq!(ended(&g), 3);
    }

    #[test]
    fn a_sound_through_the_pause_is_heard_in_it_and_only_once() {
        let mut g = Game::new();
        let rise = g.world.load_sound(RISE);
        let click = Sound {
            through_pause: true,
            ..rise
        };
        let mut speakers = Speakers::<Memory>::open();
        g.world.pause(true);
        listen(&mut speakers, &g.world);
        g.world.play(click);
        assert!(listen(&mut speakers, &g.world)[0] > 0.01);
        for _ in 0..60 {
            g.step();
            listen(&mut speakers, &g.world);
        }
        let (list, _) = g.world.sounds();
        assert!(list[0].get("ended").is_some(), "{list:?}");
        g.world.pause(false);
        assert_eq!(listen(&mut speakers, &g.world), [0.0; 2]);
    }

    #[test]
    fn a_loop_stopped_and_forgotten_between_frames_goes_quiet() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let mut speakers = Speakers::<Memory>::open();
        let music = w.play(Sound {
            looped: true,
            ..rise
        });
        listen(&mut speakers, &w);
        w.stop(music);
        for _ in 0..40 {
            let voice = w.play(rise);
            w.stop(voice);
        }
        advance(&mut w, 1);
        assert_eq!(w.sounds().1, RECENT);
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);
    }

    #[test]
    fn a_load_stops_what_played_and_starts_the_saved_loops() {
        let mut w = world();
        let rise = w.load_sound(RISE);
        let mut speakers = Speakers::<Memory>::open();
        let looped = Sound {
            looped: true,
            ..rise
        };
        let left = w.play(Sound {
            at: Some([-3.0, 0.0, 0.0]),
            ..looped
        });
        w.play(rise);
        let saved = w.parts.audio.saved(w.tick);
        assert_eq!(saved.1.len(), 1, "a sound that ends by itself is not kept");
        listen(&mut speakers, &w);
        w.stop(left);
        w.play(Sound {
            at: Some([3.0, 0.0, 0.0]),
            ..looped
        });
        assert!(listen(&mut speakers, &w)[1] > 0.01);

        // Twice: the second finds a voice with the same number still playing.
        for _ in 0..2 {
            w.parts.audio.restore(saved.clone(), BTreeMap::new());
            let [l, r] = listen(&mut speakers, &w);
            assert!(l > 0.01 && r < 0.001, "{l} {r}");
            assert_eq!(speakers.voices.len(), 1);
        }
        assert!(w.stop(left));
        assert_eq!(listen(&mut speakers, &w), [0.0; 2]);
    }

    #[test]
    fn a_missing_device_and_the_sounds_change_nothing_else() {
        let play = |sound: bool| {
            let mut g = Game::new()
                .setup(move |w| {
                    w.load_sound(RISE);
                    w.spawn((Name("a".into()), Pos::default()));
                })
                .tick(move |w| {
                    if sound && w.tick() % 7 == 0 {
                        let voice = w.play(Sound {
                            asset: 0,
                            volume: 1.0,
                            looped: true,
                            at: None,
                            speed: 1.0,
                            bus: 0,
                            resume: false,
                            through_pause: false,
                        });
                        w.move_sound(voice, [1.0, 0.0, 0.0]);
                    }
                    for (id, p) in w.each::<Pos>() {
                        w.set(id, Pos([p.0[0] + 0.1, 0.0, 0.0]));
                    }
                });
            let mut speakers = Speakers::<Missing>::open();
            for _ in 0..30 {
                g.handle(&json!({"op": "step", "n": 1}));
                speakers.follow(&g.world);
            }
            (
                g.handle(&json!({"op": "query"})),
                g.handle(&json!({"op": "describe"}))["sounds"].clone(),
            )
        };
        let first = play(true);
        assert_eq!(first, play(true));
        assert_eq!(first.1.as_array().unwrap().len(), 4);
        assert_eq!(play(false), (first.0, json!([])));
    }
}

#[cfg(test)]
mod made {
    #[test]
    fn a_sound_made_by_code_is_taken_and_plays() {
        let mut w = crate::World::default();
        let tone: Vec<f32> = (0..8000).map(|i| (i % 20) as f32 / 10.0 - 1.0).collect();
        let sound = w.add_sound(8000, 1, &tone);
        w.play(sound);
    }
}
