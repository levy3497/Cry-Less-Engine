//! Saved games: the whole `World` in one file, written and read at the end of a
//! step.
//!
//! Physics is saved as Rapier holds it, so a loaded game goes on like the one
//! that went on: speed, spin and contacts come back.
//! Not saved either: keys, the cursor, the pause, the master volume and full
//! screen, which stay as the player has them, so a menu that loads also unpauses;
//! models and sound files (kept by load order, so load the same ones in `setup`);
//! sounds that do not repeat; and variables that a system closure captured.
//! Music that repeats starts again from its beginning.
//!
//! Values are written with their field names (CBOR), so an old file still loads
//! after the game changes: a field that is gone is ignored, and a new one is
//! filled in when it has `#[serde(default)]` or is an `Option`.

#[cfg(feature = "sound")]
use crate::audio::{Bus, Started};
use crate::{Camera, Component, Game, Id, Model, Sky, World, changes::Marks, random::Random};
use ciborium::Value as Saved;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::any::TypeId;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

const MAX_BYTES: usize = 64 << 20;
/// Start of every file; the last byte is the version of `File`.
const HEAD: [u8; 4] = *b"CLE\x16";

type Values = Vec<(Id, Saved)>;

/// What is the player's and not the saved game's.
#[derive(Serialize, Deserialize)]
struct Options {
    volume: f32,
    fullscreen: bool,
    /// The game's own.
    game: Saved,
}

/// A field added here needs `#[serde(default)]`, or older files stop loading.
#[derive(Serialize, Deserialize)]
struct File {
    game: String,
    /// Of `Game::save_version`.
    #[serde(default)]
    version: u32,
    next: u64,
    tick: u64,
    camera: Camera,
    sky: Sky,
    shadows: f32,
    detail: f32,
    gravity: [f32; 3],
    slow: Option<f32>,
    random: Random,
    /// The last voice number, the loops playing and what else resumes.
    #[cfg(feature = "sound")]
    audio: (u64, Vec<Started>),
    #[cfg(feature = "sound")]
    #[serde(default)]
    buses: BTreeMap<u8, Bus>,
    objects: Vec<Id>,
    /// By type name.
    components: Vec<(String, Values)>,
    globals: Vec<(String, Saved)>,
    /// What the next step will read with `World::added` and the like.
    changes: Vec<(String, Marks)>,
    despawned: Vec<Id>,
    /// Rapier's state, in its own CBOR.
    #[cfg(feature = "physics")]
    physics: Saved,
}

pub(crate) enum Request {
    Save(String),
    Load(String),
}

impl World {
    /// Saves the game under a name at the end of this step. Needs `Game::saves`.
    pub fn save(&mut self, name: &str) {
        self.requests.push(Request::Save(name.into()));
    }

    /// Goes back to a saved game at the end of this step. When that fails the
    /// game goes on as it was; see `save_error`.
    pub fn load(&mut self, name: &str) {
        self.requests.push(Request::Load(name.into()));
    }

    /// Whether there is a save with this name, such as to show "Continue". One
    /// asked for in this step counts from the next. In a window it is read when
    /// the game opens: ask in a `tick`, not in `setup`.
    pub fn has_save(&self, name: &str) -> bool {
        self.saves.contains(name)
    }

    /// Why the last `save` or `load` failed. None when it worked.
    pub fn save_error(&self) -> Option<&str> {
        self.save_error.as_deref()
    }
}

impl Game {
    /// Allows `World::save` and `World::load`. `id` names the folder of this game
    /// in the user's data folder: never change it, or players lose their saves.
    #[track_caller]
    pub fn saves(mut self, id: &str) -> Self {
        assert!(valid(id), "invalid game id `{id}`: {NAMES}");
        self.store.game = Some(id.into());
        self
    }

    /// Lets saves of earlier versions of the game load after its components
    /// changed. `version` goes up with each such change and is kept in the file
    /// (0 without this). `change` runs for every component and global of an older
    /// save, with the version it has, its name and its fields: change the fields,
    /// rename it, or make the name empty to drop it. A save of a later version
    /// is refused.
    pub fn save_version(
        mut self,
        version: u32,
        change: fn(u32, &mut String, &mut serde_json::Value),
    ) -> Self {
        self.upgrade = Some((version, change));
        self
    }

    /// Remembers the player's choices from one run to the next: the master
    /// volume, full screen and the global `T`, for the game's own, such as keys
    /// and difficulty. Saved games leave them alone. Needs `saves`.
    #[track_caller]
    pub fn options<T>(mut self) -> Self
    where
        T: Component + Clone + Default + Serialize + DeserializeOwned,
    {
        assert!(
            self.store.game.is_some(),
            "call `Game::saves` before `options`"
        );
        self = self.register::<T>();
        self.store.options = Some(TypeId::of::<T>());
        if self.world.global::<T>().is_none() {
            self.world.set_global(T::default());
        }
        self.store.last_options = current_options(&self).unwrap_or_default();
        self
    }
}

/// Rewrites one component of an older save, see `Game::save_version`.
pub(crate) type Upgrade = fn(u32, &mut String, &mut serde_json::Value);

/// One saved component as this version of the game reads it, and its name now.
fn upgraded(
    upgrade: Option<(u32, Upgrade)>,
    from: u32,
    kind: &str,
    value: Saved,
) -> Result<(String, Saved), String> {
    let mut name = kind.to_owned();
    let Some((_, change)) = upgrade.filter(|(version, _)| from < *version) else {
        return Ok((name, value));
    };
    let mut json: serde_json::Value = value
        .deserialized()
        .map_err(|e| changed(kind, &e.to_string()))?;
    change(from, &mut name, &mut json);
    let value = Saved::serialized(&json).map_err(|e| changed(kind, &e.to_string()))?;
    Ok((name, value))
}

/// Puts back what `Codec::keep` found.
pub(crate) type Undo = Box<dyn FnOnce(&mut hecs::World)>;

/// Reads and writes one component type.
pub(crate) struct Codec {
    pub id: TypeId,
    write: fn(&hecs::World, hecs::Entity) -> Option<Result<Saved, String>>,
    read: fn(&mut hecs::World, hecs::Entity, &Saved) -> Result<(), String>,
    /// From the JSON of the tool.
    pub set: fn(&mut hecs::World, hecs::Entity, serde_json::Value) -> Result<(), String>,
    /// The component as it is now, or that there is none.
    pub keep: fn(&hecs::World, hecs::Entity) -> Undo,
}

impl Codec {
    pub fn of<T: Component + Clone + Serialize + DeserializeOwned>() -> Self {
        Self {
            id: TypeId::of::<T>(),
            write: |ecs, entity| {
                let value = Saved::serialized(&*ecs.get::<&T>(entity).ok()?);
                // Some serde attributes write what cannot be read back: refuse now.
                let checked = value.and_then(|v| v.deserialized::<T>().map(|_| v));
                Some(checked.map_err(|e| e.to_string()))
            },
            read: |ecs, entity, value| {
                let value: T = value.deserialized().map_err(|e| e.to_string())?;
                ecs.insert_one(entity, value).map_err(|e| e.to_string())
            },
            set: |ecs, entity, value| {
                let value: T = serde_json::from_value(value).map_err(|e| e.to_string())?;
                ecs.insert_one(entity, value).map_err(|e| e.to_string())
            },
            keep: |ecs, entity| {
                let old = ecs.get::<&T>(entity).ok().map(|value| (*value).clone());
                Box::new(move |ecs| {
                    // The object is still there: nothing ran in between.
                    let _ = match old {
                        Some(value) => ecs.insert_one(entity, value).is_ok(),
                        None => ecs.remove_one::<T>(entity).is_ok(),
                    };
                })
            },
        }
    }
}

/// Where the files are. In memory until a window opens, so that tests and the
/// tool never touch the player's files and always repeat.
#[derive(Default)]
pub(crate) struct Store {
    game: Option<String>,
    /// The global kept in the options file, by its place in `Game::types`.
    options: Option<TypeId>,
    /// As last read or written.
    last_options: Vec<u8>,
    /// The tick of the last write of the options.
    options_at: Option<u64>,
    pub(crate) place: Place,
    /// In a window the game does not wait for the disk to confirm a file.
    behind: bool,
    /// The file being confirmed, one at a time.
    writing: Option<(String, JoinHandle<std::io::Result<()>>)>,
    /// Why the last of those did not reach the disk.
    failed: Option<String>,
}

impl Drop for Store {
    fn drop(&mut self) {
        self.settle();
        if let Some(error) = &self.failed {
            eprintln!("{error}");
        }
    }
}

pub(crate) enum Place {
    Memory(BTreeMap<String, Vec<u8>>),
    /// None when the system tells no data folder.
    Folder(Option<PathBuf>),
}

impl Default for Place {
    fn default() -> Self {
        Self::Memory(BTreeMap::new())
    }
}

const NAMES: &str = "use 1 to 64 lowercase letters, digits, `_` or `-`";

/// Lowercase only: Windows does not tell "Slot" from "slot".
fn valid(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_' || c == b'-')
}

pub(crate) fn data_root() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(root) = var("CRYLESS_DATA_DIR") {
        return Some(root.into());
    }
    if cfg!(windows) {
        return var("LOCALAPPDATA").map(|root| Path::new(&root).join("CryLessEngine"));
    }
    var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| var("HOME").map(|home| Path::new(&home).join(".local/share")))
        .map(|root| root.join("cryless"))
}

const OPTIONS: &str = "options.bin";

fn path(root: &Option<PathBuf>, game: &str, file: &str) -> Result<PathBuf, String> {
    let root = root.as_ref().ok_or("there is no data folder")?;
    // The "save-" of a save keeps names that Windows reserves, such as "con".
    Ok(root.join(game).join(file))
}

impl Store {
    pub fn use_data_folder(&mut self) {
        self.place = Place::Folder(data_root());
        self.behind = true;
    }

    /// Waits for the file being written.
    fn settle(&mut self) {
        let Some((file, writing)) = self.writing.take() else {
            return;
        };
        let done = writing
            .join()
            .unwrap_or_else(|_| Err(std::io::Error::other("the writer stopped")));
        if let Err(e) = done {
            self.failed = Some(format!("`{file}` cannot be written: {e}"));
        }
    }

    /// The names of the saves in the data folder.
    pub fn names(&self) -> std::collections::BTreeSet<String> {
        let (Some(game), Place::Folder(Some(root))) = (&self.game, &self.place) else {
            return Default::default();
        };
        let files = std::fs::read_dir(root.join(game)).into_iter().flatten();
        files
            .flatten()
            .filter_map(|file| {
                let file = file.file_name().into_string().ok()?;
                let name = file.strip_prefix("save-")?.strip_suffix(".bin")?;
                valid(name).then(|| name.to_owned())
            })
            .collect()
    }

    fn game(&self, name: &str) -> Result<&str, String> {
        if !valid(name) {
            return Err(format!("invalid name: {NAMES}"));
        }
        let game = self.game.as_deref();
        game.ok_or_else(|| "call `Game::saves` first".into())
    }

    /// The bytes of a file of this game, or none when there is none.
    fn bytes(&self, file: &str) -> Result<Option<Vec<u8>>, String> {
        let game = self.game.as_deref().ok_or("call `Game::saves` first")?;
        let bytes = match &self.place {
            Place::Memory(files) => match files.get(file) {
                Some(bytes) => bytes.clone(),
                None => return Ok(None),
            },
            Place::Folder(root) => {
                let failed = |e| format!("the file cannot be read: {e}");
                let file = match std::fs::File::open(path(root, game, file)?) {
                    Ok(file) => file,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                    Err(e) => return Err(failed(e)),
                };
                let mut bytes = vec![];
                file.take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(failed)?;
                bytes
            }
        };
        Ok(Some(bytes))
    }

    fn read(&self, name: &str) -> Result<Option<File>, String> {
        let game = self.game(name)?;
        let Some(bytes) = self.bytes(&format!("save-{name}.bin"))? else {
            return Ok(None);
        };
        unpack(&bytes, game).map(Some).map_err(Into::into)
    }

    fn write(&mut self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.settle();
        // A file that is not a good save of this game is never overwritten.
        self.read(name)
            .map_err(|e| format!("{e}; that file was kept, use another name"))?;
        self.put(&format!("save-{name}.bin"), bytes)
    }

    /// Writes a whole file or nothing. With `behind`, what only the disk can say
    /// comes later, in `failed`.
    fn put(&mut self, file_name: &str, bytes: Vec<u8>) -> Result<(), String> {
        self.settle();
        let game = self.game.clone().ok_or("call `Game::saves` first")?;
        match &mut self.place {
            Place::Memory(files) => {
                files.insert(file_name.into(), bytes);
                Ok(())
            }
            Place::Folder(root) => {
                let path = path(root, &game, file_name)?;
                let partial = path.with_extension("part");
                let failed = |e| format!("the file cannot be written: {e}");
                std::fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(failed)?;
                let mut file = std::fs::File::create(&partial).map_err(failed)?;
                file.write_all(&bytes).map_err(failed)?;
                let finish = move || {
                    file.sync_all()?;
                    drop(file);
                    std::fs::rename(&partial, &path)
                };
                if !self.behind {
                    return finish().map_err(failed);
                }
                self.writing = Some((file_name.into(), std::thread::spawn(finish)));
                Ok(())
            }
        }
    }
}

fn pack(file: &File) -> Result<Vec<u8>, String> {
    let mut body = vec![];
    ciborium::into_writer(file, &mut body).map_err(|e| e.to_string())?;
    let sum = crc32fast::hash(&body).to_le_bytes();
    let bytes = [&HEAD[..], &sum, &body].concat();
    if bytes.len() > MAX_BYTES {
        return Err("the game is too large to save".into());
    }
    Ok(bytes)
}

fn unpack(bytes: &[u8], game: &str) -> Result<File, &'static str> {
    const DAMAGED: &str = "the file is damaged";
    if bytes.len() > MAX_BYTES {
        return Err("the file is too large");
    }
    let (head, rest) = bytes
        .split_first_chunk::<4>()
        .ok_or("it is not a saved game")?;
    if head[..3] != HEAD[..3] {
        return Err("it is not a saved game");
    }
    if head[3] != HEAD[3] {
        return Err("the file is from another version of the engine");
    }
    let (sum, body) = rest.split_first_chunk::<4>().ok_or(DAMAGED)?;
    if crc32fast::hash(body).to_le_bytes() != *sum {
        return Err(DAMAGED);
    }
    let file: File = ciborium::from_reader(body).map_err(|_| DAMAGED)?;
    if file.game != game {
        return Err("the file belongs to another game");
    }
    let ordered = file.objects.is_sorted_by(|a, b| a < b);
    if !ordered || file.objects.last().is_some_and(|id| id.0 > file.next) {
        return Err(DAMAGED);
    }
    Ok(file)
}

fn save(game: &mut Game, name: &str) -> Result<(), String> {
    let id = game.store.game(name)?.to_owned();
    let w = &mut game.world;
    let known = |t: TypeId| game.types.iter().any(|(.., codec)| codec.id == t);
    for (id, entity) in &w.ids {
        let object = w.ecs.entity(*entity).map_err(|e| e.to_string())?;
        if !object.component_types().all(known) {
            return Err(format!(
                "object {} has a component that was not registered; call `Game::register`",
                id.0
            ));
        }
    }
    if let Some(entity) = w.global {
        let global = w.ecs.entity(entity).map_err(|e| e.to_string())?;
        if let Some(kind) = global.component_types().find(|&t| !known(t)) {
            let name = w.global_names.get(&kind).copied().unwrap_or("?");
            return Err(format!(
                "the global `{name}` was not registered; call `Game::register`"
            ));
        }
    }
    let mut components = vec![];
    for (kind, _, codec) in &game.types {
        let mut values = vec![];
        for (id, entity) in &w.ids {
            if let Some(value) = (codec.write)(&w.ecs, *entity) {
                values.push((*id, value.map_err(|e| format!("`{kind}`: {e}"))?));
            }
        }
        if !values.is_empty() {
            components.push((kind.clone(), values));
        }
    }
    let mut globals = vec![];
    let mut changes = vec![];
    for (kind, _, codec) in &game.types {
        let global = w.global.filter(|_| game.store.options != Some(codec.id));
        if let Some(value) = global.and_then(|e| (codec.write)(&w.ecs, e)) {
            globals.push((kind.clone(), value.map_err(|e| format!("`{kind}`: {e}"))?));
        }
        if let Some(marks) = w.changes.now.marks.get(&codec.id) {
            changes.push((kind.clone(), marks.clone()));
        }
    }
    let file = File {
        game: id,
        version: game.upgrade.map_or(0, |(version, _)| version),
        next: w.next,
        tick: w.tick,
        camera: w.camera,
        sky: w.sky,
        shadows: w.shadows,
        detail: w.detail,
        gravity: w.gravity,
        slow: w.slow,
        random: std::mem::take(&mut w.random),
        #[cfg(feature = "sound")]
        audio: w.parts.audio.saved(w.tick),
        #[cfg(feature = "sound")]
        buses: w.parts.audio.buses(),
        objects: w.ids.keys().copied().collect(),
        components,
        globals,
        changes,
        despawned: w.changes.now.despawned.iter().copied().collect(),
        #[cfg(feature = "physics")]
        physics: Saved::Bytes(crate::physics::save(&w.parts.physics)?),
    };
    let bytes = pack(&file);
    w.random = file.random;
    game.store.write(name, bytes?)?;
    game.world.saves.insert(name.to_owned());
    Ok(())
}

fn changed(kind: &str, why: &str) -> String {
    format!("`{kind}` changed since this game was saved: {why}")
}

/// Changes the world only after everything was read.
fn load(game: &mut Game, name: &str) -> Result<(), String> {
    game.store.settle();
    let file = game.store.read(name)?.ok_or("there is no such save")?;
    #[cfg(feature = "physics")]
    let physics = crate::physics::read(file.physics.as_bytes().ok_or("the file is damaged")?)?;
    let from = file.version;
    if from > game.upgrade.map_or(0, |(version, _)| version) {
        return Err("the file is from a later version of the game".into());
    }
    let mut fresh = World::default();
    for id in file.objects {
        let entity = fresh.ecs.spawn(());
        fresh.name(id, entity);
    }
    let find = |kind: &str| {
        let found = game.types.iter().find(|(known, ..)| known == kind);
        let missing = || format!("this version of the game has no component `{kind}`");
        found.map(|(.., codec)| codec).ok_or_else(missing)
    };
    // Old names and what they are now, for the marks of the changes.
    let mut renamed = BTreeMap::new();
    for (kind, values) in file.components {
        for (id, value) in values {
            let (now, value) = upgraded(game.upgrade, from, &kind, value)?;
            renamed.insert(kind.clone(), now.clone());
            if now.is_empty() {
                continue;
            }
            let entity = *fresh.ids.get(&id).ok_or("the file is damaged")?;
            (find(&now)?.read)(&mut fresh.ecs, entity, &value).map_err(|e| changed(&now, &e))?;
        }
    }
    for (kind, value) in file.globals {
        let (now, value) = upgraded(game.upgrade, from, &kind, value)?;
        renamed.insert(kind, now.clone());
        if now.is_empty() {
            continue;
        }
        let codec = find(&now)?;
        let ecs = &mut fresh.ecs;
        let entity = *fresh.global.get_or_insert_with(|| ecs.spawn(()));
        (codec.read)(ecs, entity, &value).map_err(|e| changed(&now, &e))?;
    }
    let mut marks = BTreeMap::new();
    for (kind, kind_marks) in file.changes {
        let now = renamed.get(&kind).unwrap_or(&kind);
        match find(now) {
            Ok(codec) => {
                marks.insert(codec.id, kind_marks);
            }
            // An older save may mark what is gone.
            Err(_) if from < game.upgrade.map_or(0, |(version, _)| version) => {}
            Err(missing) => return Err(missing),
        }
    }
    let w = &mut game.world;
    for (_, model) in fresh.each::<Model>() {
        let asset = w.parts.models.get(model.asset);
        // One that is not loaded now has no clips to check.
        let lacks = |a: &std::sync::Arc<crate::model::Asset>| {
            let layers = model.layers.iter().map(|l| &l.clip);
            let mut clips = model.clip.iter().chain(layers);
            clips.any(|c| a.clip(c).is_none())
        };
        if asset.is_none_or(|a| a.as_ref().is_some_and(lacks)) {
            return Err("it uses a model or clip that this version of the game has not".into());
        }
    }
    #[cfg(feature = "sound")]
    if !w.parts.audio.has(&file.audio.1) {
        return Err("it uses a sound that this version of the game has not".into());
    }
    // The player's options stay as they are.
    let options = game.types.iter().map(|t| &t.2);
    let mut options = options.filter(|codec| game.store.options == Some(codec.id));
    let kept = options.next().and_then(|codec| {
        let value = (codec.write)(&w.ecs, w.global?)?.ok()?;
        Some((codec, value))
    });
    (w.ecs, w.ids, w.names) = (fresh.ecs, fresh.ids, fresh.names);
    w.global = fresh.global;
    if let Some((codec, value)) = kept {
        let ecs = &mut w.ecs;
        let entity = *w.global.get_or_insert_with(|| ecs.spawn(()));
        (codec.read)(ecs, entity, &value)?;
    }
    w.changes.now.marks = marks;
    w.changes.now.despawned = file.despawned.into_iter().collect();
    (w.next, w.tick) = (file.next, file.tick);
    (w.camera, w.sky, w.random) = (file.camera, file.sky, file.random);
    w.before = None;
    (w.shadows, w.detail) = (file.shadows, file.detail);
    (w.gravity, w.slow) = (file.gravity, file.slow);
    #[cfg(feature = "sound")]
    w.parts.audio.restore(file.audio, file.buses);
    #[cfg(feature = "physics")]
    crate::physics::restore(&mut game.world, physics);
    for loaded in &game.loaded {
        loaded(&mut game.world);
    }
    Ok(())
}

/// Where a test keeps the save it asks for.
const TEST: &str = "cle-test";

impl Game {
    /// The game as the bytes of a save, for a test.
    pub(crate) fn snapshot(&mut self) -> Result<Vec<u8>, String> {
        save(self, TEST)?;
        Ok(self.saved(TEST)?.unwrap_or_default())
    }

    pub(crate) fn restore(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.store
            .put(&format!("save-{TEST}.bin"), bytes.to_vec())?;
        load(self, TEST)
    }

    pub(crate) fn saved(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.store.game(name)?;
        self.store.bytes(&format!("save-{name}.bin"))
    }
}

/// The options as they are now, in the bytes of their file.
fn current_options(game: &Game) -> Option<Vec<u8>> {
    let kind = game.store.options?;
    let w = &game.world;
    let (.., codec) = game.types.iter().find(|t| t.2.id == kind)?;
    let options = Options {
        #[cfg(feature = "sound")]
        volume: w.master_volume(),
        #[cfg(not(feature = "sound"))]
        volume: 1.0,
        fullscreen: w.input.fullscreen,
        game: (codec.write)(&w.ecs, w.global?)?.ok()?,
    };
    let mut bytes = vec![];
    ciborium::into_writer(&options, &mut bytes).ok()?;
    Some(bytes)
}

/// Writes the options when the game or the player changed one, at most once a
/// second: a slider being dragged would write the disk at every step. `now` writes
/// what waits, as the game closes.
pub(crate) fn keep_options(game: &mut Game, now: bool) {
    let Some(bytes) = current_options(game) else {
        return;
    };
    if bytes == game.store.last_options {
        return;
    }
    let tick = game.world.tick;
    let recent = |at: u64| tick >= at && tick - at < 60;
    if !now && game.store.options_at.is_some_and(recent) {
        return;
    }
    game.store.options_at = Some(tick);
    game.store.last_options.clone_from(&bytes);
    if let Err(error) = game.store.put(OPTIONS, bytes) {
        report(game, format!("cannot keep the options: {error}"));
    }
}

/// Brings back what an earlier run kept. A file that cannot be read is told and
/// left alone until the player changes an option.
pub(crate) fn load_options(game: &mut Game) {
    let Some(kind) = game.store.options else {
        return;
    };
    let done = (|| {
        let Some(bytes) = game.store.bytes(OPTIONS)? else {
            return Ok(());
        };
        let options: Options =
            ciborium::from_reader(bytes.as_slice()).map_err(|_| "the file is damaged")?;
        let w = &mut game.world;
        #[cfg(feature = "sound")]
        w.set_master_volume(options.volume);
        w.input.fullscreen = options.fullscreen;
        let found = game.types.iter().find(|t| t.2.id == kind);
        let (.., codec) = found.ok_or("they are not registered")?;
        let ecs = &mut w.ecs;
        let entity = *w.global.get_or_insert_with(|| ecs.spawn(()));
        (codec.read)(ecs, entity, &options.game)
    })();
    game.store.last_options = current_options(game).unwrap_or_default();
    if let Err(error) = done {
        report(game, format!("cannot read the options: {error}"));
    }
}

fn report(game: &mut Game, error: String) {
    eprintln!("{error}");
    game.world.save_error = Some(error);
}

/// Answers what the systems asked for in this step, in order.
pub(crate) fn serve(game: &mut Game) {
    let requests = std::mem::take(&mut game.world.requests);
    if !requests.is_empty() {
        game.world.save_error = None;
    }
    for request in requests {
        let (verb, name, done) = match &request {
            Request::Save(name) => ("save", name, save(game, name)),
            Request::Load(name) => ("load", name, load(game, name)),
        };
        if let Err(error) = done {
            report(game, format!("cannot {verb} `{name}`: {error}"));
        }
    }
    keep_options(game, false);
    let written = game.store.writing.as_ref();
    if written.is_some_and(|(_, writing)| writing.is_finished()) {
        game.store.settle();
    }
    if let Some(error) = game.store.failed.take() {
        report(game, error);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;
    use std::fs;

    #[derive(Clone, Serialize, Deserialize)]
    struct Score {
        points: u32,
        best: Option<String>,
        lifts: Vec<Id>,
    }

    #[test]
    fn has_save_knows_the_saves_made_and_the_ones_on_disk() {
        let mut g = Game::empty().saves("test");
        g.world.save("a");
        assert!(!g.world.has_save("a"));
        g.handle(&serde_json::json!({"op": "step", "n": 1}));
        assert!(g.world.has_save("a") && !g.world.has_save("b"));

        let root = std::env::temp_dir().join(format!("cle-names-{}", std::process::id()));
        fs::create_dir_all(root.join("test")).unwrap();
        for file in ["save-old.bin", "save-half.part", "options.bin"] {
            fs::write(root.join("test").join(file), []).unwrap();
        }
        g.store.place = Place::Folder(Some(root.clone()));
        assert_eq!(Vec::from_iter(g.store.names()), ["old"]);
        fs::remove_dir_all(root).unwrap();
    }

    /// Every kind of state at once. "s" saves and "l" loads.
    fn game() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .register::<Score>()
            .setup(|w| {
                let still = |at, size| {
                    (
                        Pos(at),
                        Shape::Box(size),
                        Collider::from(Shape::Box(size)),
                        Solid,
                    )
                };
                w.spawn(still([0.0, -0.5, 0.0], [40.0, 1.0, 40.0]));
                let lift = w.spawn(still([0.0, 0.1, 0.0], [2.0, 0.2, 2.0]));
                let gone = w.spawn((Pos::default(),));
                w.despawn(gone);
                let shape = Shape::Capsule {
                    radius: 0.3,
                    height: 1.8,
                };
                let model = w.load_model(include_bytes!("../fixtures/clips.glb"));
                w.spawn((
                    Name("rider".into()),
                    Pos([0.0, 1.1, 0.0]),
                    shape,
                    Collider::from(shape),
                    Walker {
                        step: 0.3,
                        slope: 45.0,
                        ..Walker::new(80.0)
                    },
                    model.play("reach"),
                ));
                let score = Score {
                    points: 0,
                    best: Some("ana".into()),
                    lifts: vec![lift],
                };
                w.spawn((
                    score,
                    Pos([0.0, 1.0, 0.0]),
                    Shape::Box([1.0; 3]),
                    Collider::from(Shape::Box([1.0; 3])),
                    Sensor,
                ));
                w.spawn((
                    Text::new("olá", [0.5, 0.1]),
                    Color([0.1, 0.2, 0.3]),
                    Rotation([10.0, 20.0, 30.0]),
                    Light {
                        color: [1.0, 0.5, 0.0],
                        range: 4.0,
                        shadow: false,
                    },
                    Material {
                        pattern: Some(Pattern::Checker {
                            size: 0.5,
                            color: [0.2; 3],
                        }),
                        ..Material::default()
                    },
                ));
            })
            .tick(|w| {
                for (id, mut score) in w.each::<Score>() {
                    score.points += w.random(1..=6) + w.touching(id).len() as u32 * 100;
                    for lift in &score.lifts {
                        let Pos([x, y, z]) = w.get(*lift).unwrap();
                        w.set(*lift, Pos([x + 0.02, y + 0.01, z]));
                    }
                    w.set(id, score);
                }
                w.camera.eye[0] += 0.5;
                w.sky.sun[0] += 0.01;
                w.sky.background[2] += 0.001;
                if w.tick().is_multiple_of(25) {
                    w.spawn((Name("late".into()), Pos::default()));
                }
                if w.pressed("s") {
                    w.save("slot");
                }
                if w.pressed("l") {
                    w.load("slot");
                }
            })
    }

    fn press(g: &mut Game, key: &str) -> Value {
        g.handle(&json!({"op": "input", "held": [key]}));
        let reply = g.handle(&json!({"op": "step", "n": 1}));
        g.handle(&json!({"op": "input", "held": []}));
        reply
    }

    fn run(g: &mut Game, n: u32) {
        g.handle(&json!({"op": "step", "n": n}));
    }

    /// All that a game can see.
    fn state(g: &mut Game) -> Value {
        let mut all = g.handle(&json!({"op": "query"}));
        all["camera"] = json!(g.world.camera);
        all["sky"] = json!(g.world.sky);
        all["next"] = json!(g.world.next);
        all["random"] = json!(g.world.random);
        all["touching"] = json!(g.world.touching(Id(5)));
        all["ray"] = json!(g.world.ray([0.0, 9.0, 0.0], [0.0, -9.0, 0.0], None));
        all
    }

    fn folder(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("cle-save-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        root
    }

    fn game_in(root: &Path) -> Game {
        let mut g = game();
        g.store.place = Place::Folder(Some(root.into()));
        g
    }

    #[test]
    fn a_loaded_world_is_equal_and_continues_equal() {
        let root = folder("equal");
        let mut g = game_in(&root);
        run(&mut g, 30);
        assert_eq!(press(&mut g, "s")["tick"], 31);
        let saved = state(&mut g);
        // The lift that rose into the sensor, and the walker.
        assert_eq!(saved["touching"], json!([2, 4]));
        run(&mut g, 60);
        let later = state(&mut g);
        assert_ne!(saved, later);

        assert_eq!(press(&mut g, "l"), json!({"tick": 31}));
        assert_eq!(state(&mut g), saved);
        run(&mut g, 60);
        assert_eq!(state(&mut g), later);

        // Another run of the game, as after closing it.
        let mut other = game_in(&root);
        run(&mut other, 7);
        press(&mut other, "l");
        assert_eq!(state(&mut other), saved);
        run(&mut other, 60);
        assert_eq!(state(&mut other), later);
        fs::remove_dir_all(root).unwrap();
    }

    /// Boxes falling on one another and spinning, saved in the air.
    #[test]
    fn a_loaded_body_goes_on_as_it_would_have() {
        fn blank() -> Game {
            Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .saves("test")
                .setup(|w| {
                    let floor = Shape::Box([20.0, 1.0, 20.0]);
                    w.spawn((Pos([0.0, -0.5, 0.0]), Collider::from(floor), Solid));
                    for i in 0..6 {
                        let cube = Shape::Box([1.0; 3]);
                        let at = [i as f32 * 0.3, 1.0 + i as f32 * 1.2, 0.0];
                        w.spawn((Pos(at), Collider::from(cube), Body::new(2.0)));
                    }
                })
        }
        let state = |g: &mut Game| g.handle(&json!({"op": "query"}));
        let mut g = blank();
        run(&mut g, 50);
        g.world.save("a");
        run(&mut g, 1);
        let saved = state(&mut g);
        run(&mut g, 90);
        let later = state(&mut g);

        g.world.load("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        run(&mut g, 90);
        assert_eq!(state(&mut g), later);

        let mut other = blank();
        other.store = std::mem::take(&mut g.store);
        other.world.load("a");
        run(&mut other, 1);
        assert_eq!(state(&mut other)["objects"], saved["objects"]);
        run(&mut other, 90);
        assert_eq!(state(&mut other), later);
    }

    #[derive(Clone, Serialize, Deserialize)]
    struct Radio(Voice);

    fn music(sounds: usize) -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .register::<Radio>()
            .setup(move |w| {
                for _ in 0..sounds {
                    w.load_sound(include_bytes!("../fixtures/fall.ogg"));
                }
            })
    }

    fn sound(asset: usize, looped: bool) -> Sound {
        Sound {
            asset,
            volume: 1.0,
            looped,
            at: None,
            speed: 1.0,
            bus: 0,
            resume: false,
            through_pause: false,
        }
    }

    #[test]
    fn saved_music_comes_back_under_its_voice() {
        let mut g = music(2);
        g.world.play(sound(0, false));
        let voice = g.world.play(sound(1, true));
        let radio = g.world.spawn((Radio(voice),));
        g.world.save("a");
        run(&mut g, 1);

        // Another run, where the same number is another sound.
        let mut other = music(2);
        other.store = std::mem::take(&mut g.store);
        for _ in 0..5 {
            other.world.play(sound(0, true));
        }
        other.world.load("a");
        run(&mut other, 1);
        assert_eq!(other.world.save_error(), None);
        let (list, total) = other.world.sounds();
        assert_eq!((total, &list[0]["sound"]), (1, &json!(1)));
        let Radio(kept) = other.world.get(radio).unwrap();
        assert_eq!(kept, voice);
        assert_eq!(other.world.play(sound(0, false)), Voice(3));
        assert!(other.world.stop(kept));

        let mut fewer = music(1);
        fewer.store = other.store;
        let playing = fewer.world.play(sound(0, true));
        fewer.world.load("a");
        run(&mut fewer, 1);
        let error = fewer.world.save_error().unwrap();
        assert!(error.contains("sound"), "{error}");
        assert!(fewer.world.stop(playing), "nothing changed");
    }

    #[test]
    fn a_save_confirmed_behind_is_whole_for_the_next_load_and_on_close() {
        let root = folder("behind");
        let mut g = game_in(&root);
        g.store.behind = true;
        run(&mut g, 5);
        press(&mut g, "s");
        assert_eq!(press(&mut g, "l").get("save_error"), None);
        assert_eq!(g.world.tick(), 6, "it went back to the save");
        press(&mut g, "s");
        drop(g);
        assert!(root.join("test/save-slot.bin").exists());
        assert!(!root.join("test/save-slot.part").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn keys_and_cursor_stay_with_the_player() {
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test");
        g.world.save("a");
        run(&mut g, 1);
        g.world.capture_cursor(true);
        g.handle(&json!({"op": "input", "held": ["w"]}));
        g.world.load("a");
        run(&mut g, 1);
        assert_eq!((g.world.save_error(), g.world.tick()), (None, 1));
        assert!(g.world.pressed("w") && !g.world.just_pressed("w"));
        assert!(g.world.cursor_captured());

        g.world.save("b");
        run(&mut g, 1);
        g.world.capture_cursor(false);
        g.handle(&json!({"op": "input", "held": []}));
        g.world.load("b");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        assert!(!g.world.pressed("w") && !g.world.cursor_captured());
    }

    #[test]
    fn bad_files_are_refused_and_kept() {
        let root = folder("bad");
        let mut g = game_in(&root);
        assert!(
            press(&mut g, "l")["save_error"]
                .as_str()
                .unwrap()
                .contains("no such")
        );
        press(&mut g, "s");
        let path = root.join("test/save-slot.bin");
        let good = fs::read(&path).unwrap();
        assert!(!path.with_extension("part").exists());

        let mut newer = good.clone();
        newer[3] += 1;
        let mut file = unpack(&good, "test").unwrap();
        file.game = "other".into();
        for (bytes, why) in [
            (b"{}".to_vec(), "not a saved game"),
            (b"plain text".to_vec(), "not a saved game"),
            (newer, "another version"),
            (pack(&file).unwrap(), "another game"),
            (vec![0; MAX_BYTES + 1], "too large"),
            (good[..good.len() - 1].to_vec(), "damaged"),
        ] {
            fs::write(&path, &bytes).unwrap();
            for key in ["l", "s"] {
                let mut twin = game_in(&root);
                let reply = press(&mut twin, key);
                let error = reply["save_error"].as_str().unwrap();
                assert!(error.contains(why), "{error}");
                assert_eq!(reply["tick"], 1, "the game goes on");
                assert!(fs::read(&path).unwrap() == bytes, "the file is kept");
            }
        }
        fs::write(&path, &good).unwrap();
        assert!(press(&mut g, "l")["save_error"].is_null());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn any_damaged_byte_is_noticed() {
        let mut g = game();
        press(&mut g, "s");
        let Place::Memory(files) = &g.store.place else {
            panic!("a game starts without touching the disk");
        };
        let good = files["save-slot.bin"].clone();
        assert!(unpack(&good, "test").is_ok());
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 0x10;
            assert!(unpack(&bad, "test").is_err(), "byte {at}");
            assert!(unpack(&good[..at], "test").is_err(), "cut at {at}");
        }
    }

    #[test]
    fn names_cannot_leave_the_folder() {
        for name in ["", "../a", "a/b", "a\\b", "a.b", "C:", "Slot", "é"] {
            let mut g = Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .saves("test");
            g.world.save(name);
            run(&mut g, 1);
            let error = g.world.save_error().unwrap();
            assert!(error.contains("invalid name"), "{error}");
        }
        assert!(!valid(&"a".repeat(65)) && valid("slot-1_a"));
        let mut g = Game::new().setup(|w| w.gravity = [0.0, -9.81, 0.0]);
        g.world.save("a");
        run(&mut g, 1);
        assert!(g.world.save_error().unwrap().contains("Game::saves"));
    }

    #[test]
    fn an_old_file_loads_into_a_changed_game() {
        mod old {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life {
                pub points: u32,
                pub gone: u32,
            }
        }
        mod new {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life {
                #[serde(default)]
                pub armor: u32,
                pub points: u32,
            }
        }
        mod strict {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life {
                pub points: u32,
                pub armor: u32,
            }
        }
        fn blank() -> Game {
            Game::new()
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .saves("test")
        }
        let mut g = blank().register::<old::Life>();
        let life = old::Life { points: 3, gone: 9 };
        let id = g.world.spawn((life,));
        g.world.save("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);

        let mut newer = blank().register::<new::Life>();
        newer.store = g.store;
        newer.world.load("a");
        run(&mut newer, 1);
        assert_eq!(newer.world.save_error(), None);
        let life = newer.world.get::<new::Life>(id).unwrap();
        assert_eq!((life.points, life.armor), (3, 0));

        let mut without_default = blank().register::<strict::Life>();
        without_default.store = newer.store;
        without_default.world.load("a");
        run(&mut without_default, 1);
        let error = without_default.world.save_error().unwrap();
        assert!(error.contains("`Life` changed"), "{error}");
        assert!(error.contains("armor"), "{error}");
    }

    #[test]
    fn an_old_save_is_rewritten_by_the_game() {
        mod old {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life(pub u32, pub u32);
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Gone(pub u32);
        }
        #[derive(Clone, Serialize, Deserialize)]
        struct Health {
            now: u32,
            most: u32,
        }
        fn blank() -> Game {
            Game::new().saves("test")
        }
        let mut g = blank().register::<old::Life>().register::<old::Gone>();
        let id = g.world.spawn((old::Life(3, 9), old::Gone(1)));
        g.world.save("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);

        let mut newer = blank()
            .register::<Health>()
            .save_version(1, |from, name, value| {
                assert_eq!(from, 0);
                match name.as_str() {
                    "Life" => {
                        *name = "Health".into();
                        *value = json!({"now": value[0], "most": value[1]});
                    }
                    "Gone" => name.clear(),
                    _ => {}
                }
            });
        newer.store = g.store;
        newer.world.load("a");
        run(&mut newer, 1);
        assert_eq!(newer.world.save_error(), None);
        let health = newer.world.get::<Health>(id).unwrap();
        assert_eq!((health.now, health.most), (3, 9));

        newer.world.save("b");
        run(&mut newer, 1);
        let mut before = blank().register::<Health>();
        before.store = newer.store;
        before.world.load("b");
        run(&mut before, 1);
        let error = before.world.save_error().unwrap();
        assert!(error.contains("later version"), "{error}");
    }

    #[derive(Clone, Default, Serialize, Deserialize)]
    struct Choices {
        jump: String,
    }

    fn with_options() -> Game {
        Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .options::<Choices>()
    }

    #[test]
    fn options_come_back_and_saves_leave_them_alone() {
        let mut g = with_options();
        run(&mut g, 1);
        let Place::Memory(files) = &g.store.place else {
            panic!("a game starts without touching the disk");
        };
        assert!(files.is_empty(), "nothing changed, nothing written");
        g.world.save("a");
        run(&mut g, 1);
        g.world.set_master_volume(0.25);
        g.world.set_fullscreen(true);
        g.world.set_global(Choices { jump: "x".into() });
        run(&mut g, 1);
        g.world.load("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        assert_eq!(g.world.global::<Choices>().unwrap().jump, "x");

        let mut next = with_options();
        next.store.place = std::mem::take(&mut g.store.place);
        load_options(&mut next);
        assert_eq!(next.world.save_error(), None);
        assert_eq!(next.world.master_volume(), 0.25);
        assert!(next.world.fullscreen());
        assert_eq!(next.world.global::<Choices>().unwrap().jump, "x");

        next.store.put(OPTIONS, b"junk".to_vec()).unwrap();
        load_options(&mut next);
        assert!(next.world.save_error().unwrap().contains("options"));
    }

    #[test]
    fn what_cannot_come_back_is_an_error() {
        mod old {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life(pub u32);
        }
        mod new {
            #[derive(Clone, serde::Serialize, serde::Deserialize)]
            pub struct Life(pub u32, pub u32);
        }
        let mut g = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .saves("test")
            .register::<old::Life>();
        g.world.spawn((old::Life(3),));
        g.world.save("a");
        run(&mut g, 1);
        assert_eq!(g.world.save_error(), None);
        let store = std::mem::take(&mut g.store);

        let mut changed = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .register::<new::Life>();
        changed.store = store;
        changed.world.load("a");
        run(&mut changed, 1);
        let error = changed.world.save_error().unwrap();
        assert!(error.contains("`Life` changed"), "{error}");
        assert!(changed.world.ids.is_empty(), "nothing was half loaded");

        let mut without = Game::new().setup(|w| w.gravity = [0.0, -9.81, 0.0]);
        without.store = changed.store;
        without.world.load("a");
        run(&mut without, 1);
        let error = without.world.save_error().unwrap();
        assert!(error.contains("no component `Life`"), "{error}");

        without.world.spawn((old::Life(3),));
        without.world.save("b");
        run(&mut without, 1);
        let error = without.world.save_error().unwrap();
        assert!(error.contains("not registered"), "{error}");
        let ids: Vec<_> = without.world.ids.keys().copied().collect();
        for id in ids {
            without.world.despawn(id);
        }
        without.world.set_global(old::Life(1));
        without.world.save("c");
        run(&mut without, 1);
        let error = without.world.save_error().unwrap();
        assert!(error.contains("old::Life` was not registered"), "{error}");

        // The model of the save is not loaded in this game.
        let mut g = game();
        press(&mut g, "s");
        let mut bare = Game::new()
            .setup(|w| w.gravity = [0.0, -9.81, 0.0])
            .register::<Score>();
        bare.store = g.store;
        bare.world.load("slot");
        run(&mut bare, 1);
        assert!(bare.world.save_error().unwrap().contains("model"));
    }
}
