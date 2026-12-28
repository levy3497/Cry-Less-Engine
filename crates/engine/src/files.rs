//! Models and sounds read from files in `resources/` while the game runs. A file
//! is read in another thread and enters the world only when the game asks, with
//! `World::finish_loading`, so the disk never decides the step.

use crate::{Model, World, model};
#[cfg(feature = "sound")]
use crate::{Sound, audio};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::SystemTime;

/// Next to the executable, or in the folder the game runs in.
const FOLDER: &str = "resources";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Model,
    #[cfg(feature = "sound")]
    Sound,
}

enum Data {
    Model(Arc<model::Asset>),
    #[cfg(feature = "sound")]
    Sound(Box<audio::Clip>),
}

/// When the file was written and its size: enough to see that it changed.
type Stamp = Option<(SystemTime, u64)>;
type Read = (Stamp, Result<Data, String>);

struct File {
    name: String,
    kind: Kind,
    /// Its place among the models or the sounds. It never changes.
    asset: usize,
    stamp: Stamp,
    loading: Option<JoinHandle<Read>>,
}

#[derive(Default)]
pub(crate) struct Files(Vec<File>);

impl Files {
    pub(crate) fn count(&self) -> usize {
        self.0.len()
    }
}

fn path(name: &str) -> PathBuf {
    let relative = Path::new(FOLDER).join(name);
    let exe = std::env::current_exe().ok();
    let beside = exe.and_then(|exe| Some(exe.parent()?.join(&relative)));
    beside.filter(|p| p.exists()).unwrap_or(relative)
}

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// Files read at the same time: one per core but the one the game runs on, so
/// that a game with many files does not fight itself for the disk and the cores.
struct Turn;

static READING: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());

impl Turn {
    fn take() -> Self {
        let most = std::thread::available_parallelism().map_or(1, |n| n.get().max(2) - 1);
        let (count, freed) = &READING;
        let count = count.lock().unwrap_or_else(PoisonError::into_inner);
        let mut count = freed
            .wait_while(count, |count| *count >= most)
            .unwrap_or_else(PoisonError::into_inner);
        *count += 1;
        Self
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        let (count, freed) = &READING;
        *count.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        freed.notify_one();
    }
}

fn read(name: &str, kind: Kind) -> Read {
    let path = path(name);
    // Taken first: a file written during the read is seen as changed again.
    let stamp = stamp(&path);
    let data = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|bytes| match kind {
            Kind::Model => model::load(&bytes).map(Data::Model),
            #[cfg(feature = "sound")]
            Kind::Sound => audio::load(bytes).map(|s| Data::Sound(Box::new(s))),
        });
    (stamp, data)
}

impl World {
    /// The bytes of any file of `resources/`, such as `"levels/first.json"`: tables,
    /// levels, dialogue, whatever the game reads for itself, found where the models
    /// are. It is read at once, so call it where a wait does not show. It may have
    /// changed since the game was saved.
    pub fn read_file(&self, name: &str) -> Result<Vec<u8>, String> {
        std::fs::read(path(name)).map_err(|e| format!("cannot read `{name}`: {e}"))
    }

    /// A GLB of `resources/`, such as `"hero.glb"`. It is read in another thread
    /// and shows after `finish_loading`. Asking again gives the same model.
    pub fn model_file(&mut self, name: &str) -> Model {
        Model::new(self.request(name, Kind::Model))
    }

    #[cfg(feature = "sound")]
    /// A WAV or OGG of `resources/`. Call `finish_loading` before playing it.
    pub fn sound_file(&mut self, name: &str) -> Sound {
        let sound = Sound::new(self.request(name, Kind::Sound));
        self.parts.audio.name(sound.asset, name);
        sound
    }

    /// Waits for every file asked for, and puts them in the game. Call it at the
    /// step where the game needs them: at the end of `setup`, or after a
    /// loading screen had some steps to show.
    #[track_caller]
    pub fn finish_loading(&mut self) {
        for at in 0..self.parts.files.0.len() {
            let Some(loading) = self.parts.files.0[at].loading.take() else {
                continue;
            };
            let (stamp, data) = loading
                .join()
                .unwrap_or_else(|_| (None, Err("it is damaged".into())));
            let file = &mut self.parts.files.0[at];
            file.stamp = stamp;
            let asset = file.asset;
            match data {
                Ok(data) => self.put(asset, data),
                Err(error) => panic!("cannot load `{}`: {error}", self.parts.files.0[at].name),
            }
        }
    }

    /// Frees the memory of a model. Objects that use it are not drawn; loading
    /// it again brings them back.
    pub fn unload_model(&mut self, model: &Model) {
        if let Some(slot) = self.parts.models.get_mut(model.asset) {
            *slot = None;
            self.touch_all();
            self.forget(Kind::Model, model.asset);
        }
    }

    #[cfg(feature = "sound")]
    /// Stops a sound and frees its memory.
    pub fn unload_sound(&mut self, sound: &Sound) {
        self.parts.audio.unload(sound.asset);
        self.forget(Kind::Sound, sound.asset);
    }

    /// The files asked for since there were `from` of them are of a region.
    pub(crate) fn regional_files(&mut self, from: usize) {
        for file in &self.parts.files.0[from..] {
            if file.kind == Kind::Model {
                self.parts.regional.insert(file.asset);
            }
        }
    }

    pub(crate) fn unload_unused_regional(&mut self) {
        let mut unused = self.parts.regional.clone();
        for (_, model) in self.ecs.query_mut::<(hecs::Entity, &Model)>() {
            unused.remove(&model.asset);
        }
        for asset in unused {
            self.unload_model(&Model::new(asset));
        }
    }

    fn forget(&mut self, kind: Kind, asset: usize) {
        for file in &mut self.parts.files.0 {
            if file.kind == kind && file.asset == asset {
                file.loading = None;
            }
        }
    }

    fn request(&mut self, name: &str, kind: Kind) -> usize {
        let found = self.parts.files.0.iter();
        let found = found
            .enumerate()
            .find(|(_, f)| f.name == name && f.kind == kind);
        let (at, asset) = match found.map(|(at, f)| (at, f.asset)) {
            Some(found) => found,
            None => {
                let asset = match kind {
                    Kind::Model => {
                        self.parts.models.push(None);
                        self.parts.models.len() - 1
                    }
                    #[cfg(feature = "sound")]
                    Kind::Sound => self.parts.audio.reserve(),
                };
                self.parts.files.0.push(File {
                    name: name.to_owned(),
                    kind,
                    asset,
                    stamp: None,
                    loading: None,
                });
                (self.parts.files.0.len() - 1, asset)
            }
        };
        let here = self.loaded(kind, asset);
        let file = &mut self.parts.files.0[at];
        if !here && file.loading.is_none() {
            let name = file.name.clone();
            file.loading = Some(std::thread::spawn(move || {
                let _turn = Turn::take();
                read(&name, kind)
            }));
        }
        asset
    }

    fn loaded(&self, kind: Kind, asset: usize) -> bool {
        match kind {
            Kind::Model => self.parts.models.get(asset).is_some_and(Option::is_some),
            #[cfg(feature = "sound")]
            Kind::Sound => self.parts.audio.loaded(asset),
        }
    }

    fn put(&mut self, asset: usize, data: Data) {
        match data {
            Data::Model(data) => {
                self.parts.models[asset] = Some(data);
                self.touch_all();
            }
            #[cfg(feature = "sound")]
            Data::Sound(data) => self.parts.audio.put(asset, *data),
        }
    }

    /// The file of a model, when it came from one.
    pub(crate) fn model_name(&self, asset: usize) -> Option<&str> {
        let mut files = self.parts.files.0.iter();
        let file = files.find(|f| f.kind == Kind::Model && f.asset == asset);
        file.map(|f| f.name.as_str())
    }

    /// Reads again the loaded files that changed on disk: their names, and what
    /// went wrong with the others, which stay as they were.
    pub(crate) fn reload_files(&mut self) -> (Vec<String>, Vec<String>) {
        let (mut done, mut failed) = (vec![], vec![]);
        for at in 0..self.parts.files.0.len() {
            let file = &self.parts.files.0[at];
            let (kind, asset) = (file.kind, file.asset);
            if !self.loaded(kind, asset) || stamp(&path(&file.name)) == file.stamp {
                continue;
            }
            let name = file.name.clone();
            let (stamp, data) = read(&name, kind);
            self.parts.files.0[at].stamp = stamp;
            match data {
                Ok(data) => {
                    self.put(asset, data);
                    done.push(name);
                }
                Err(error) => failed.push(format!("{name}: {error}")),
            }
        }
        (done, failed)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Game, Pos};
    use serde_json::json;
    use std::path::PathBuf;

    const CLIPS: &[u8] = include_bytes!("../fixtures/clips.glb");
    const RISE: &[u8] = include_bytes!("../fixtures/rise.wav");

    /// An absolute name leaves `resources/` out.
    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cle-files-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn a_file_enters_when_asked_and_loading_again_does_not_pile_up() {
        let root = folder("load");
        let path = root.join("a.glb").display().to_string();
        std::fs::write(&path, CLIPS).unwrap();
        let mut g = Game::new();
        let w = &mut g.world;
        let model = w.model_file(&path);
        crate::lit(w);
        w.spawn((Pos::default(), model.clone()));
        assert!(w.asset(&model).is_none());
        let warned = g.handle(&json!({"op":"describe"}));
        assert_eq!(warned["warnings"][0]["code"], "model_not_loaded");
        let w = &mut g.world;
        w.finish_loading();
        assert!(w.asset(&model).is_some());
        for _ in 0..3 {
            w.unload_model(&model);
            assert!(w.asset(&model).is_none());
            assert_eq!(w.model_file(&path).asset, model.asset);
            w.finish_loading();
        }
        assert_eq!(w.parts.models.len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_changed_file_replaces_the_model_and_a_broken_one_does_not() {
        let root = folder("swap");
        let path = root.join("a.glb").display().to_string();
        std::fs::write(&path, CLIPS).unwrap();
        let mut g = Game::new();
        g.world.model_file(&path);
        g.world.finish_loading();
        let same = g.handle(&json!({"op":"files"}));
        assert_eq!(same["reloaded"], json!([]));
        assert_eq!(g.handle(&json!({"op":"query"}))["models"][0]["file"], path);

        let square =
            crate::model::sheet(gltf::texture::WrappingMode::Repeat, false, [1.0; 3], None);
        std::fs::write(&path, &square).unwrap();
        let swapped = g.handle(&json!({"op":"files"}));
        assert_eq!(swapped["reloaded"], json!([path]));
        let models = g.handle(&json!({"op":"query"}))["models"].clone();
        assert_eq!(models[0]["clips"], json!([]));

        std::fs::write(&path, b"glTF, cut").unwrap();
        let broken = g.handle(&json!({"op":"files"}));
        assert!(broken["failed"][0].as_str().unwrap().contains("a.glb"));
        assert_eq!(g.handle(&json!({"op":"query"}))["models"], models);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn an_unloaded_sound_stops() {
        let root = folder("sound");
        let path = root.join("a.wav").display().to_string();
        std::fs::write(&path, RISE).unwrap();
        let mut g = Game::new();
        let sound = g.world.sound_file(&path);
        g.world.finish_loading();
        g.world.play(sound);
        g.handle(&json!({"op":"step","n":1}));
        assert_eq!(g.world.sounds().1, 1);
        g.world.unload_sound(&sound);
        g.handle(&json!({"op":"step","n":1}));
        assert_eq!(g.world.sounds().1, 0);
        std::fs::remove_dir_all(root).unwrap();
    }
}

#[cfg(test)]
mod read {
    #[test]
    fn a_missing_file_is_told_by_name() {
        let w = crate::World::default();
        let told = w.read_file("no/such.txt").unwrap_err();
        assert!(told.contains("no/such.txt"), "{told}");
    }
}
