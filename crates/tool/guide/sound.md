## Sound

```rust
use cryless::{Sound, Voice, World};

/// WAV or OGG.
fn music(w: &mut World) -> Voice {
    let sound = w.sound_file("music.ogg"); // in `setup`; keep the `Sound` in a component
    w.finish_loading();
    w.play(Sound { looped: true, volume: 0.4, ..sound })
}

fn door(w: &mut World, sound: Sound, at: [f32; 3]) {
    w.play(Sound { at: Some(at), ..sound }); // farther from the camera, quieter
}

fn quieter(w: &mut World, voice: Voice) {
    w.set_volume(voice, 0.1); // also `move_sound` and `stop`; false if it already ended
}
```

A sound that no file has, made by code: `w.add_sound(rate, channels, &samples)` in `setup`, with samples from -1 to 1. Make loops of it and drive them with `set_speed` and `set_volume` (a motor, wind, a tone that follows a value), or one short sound for each thing that happens.

A sound longer than 10 s stays in memory as the file and is opened when it plays; nothing changes in the game's code.

In `World::pause(true)` every sound waits, the ones started then included. With `Sound { through_pause: true, ..sound }` it plays through the pause: menu clicks, the music of a pause screen.

## Muffling, echoing and changing pitch

```rust
use cryless::{Bus, Sound, Voice, World};

/// Bus 0 is the direct mix. Put on one bus (1 to 255) what changes together.
fn step_sound(w: &mut World, sound: Sound) -> Voice {
    let speed = w.random(0.9..1.1);
    w.play(Sound { bus: 1, speed, ..sound })
}

/// Also applies to what is already playing, without restarting.
fn dive(w: &mut World, under: bool) {
    let low_pass = if under { 400.0 } else { 0.0 }; // hertz; 0 turns it off
    w.set_bus(1, Bus { low_pass, reverb: 0.0 }); // `reverb`: 0 nothing, 1 only the echo
}

fn engine(w: &mut World, voice: Voice, throttle: f32) {
    w.set_speed(voice, 0.8 + throttle); // speed and pitch together; 1 is as recorded
}
```

To filter a single sound, give it a bus of its own. The bus is chosen when playing (`Sound::bus`) and does not change later. Buses go into the save.

A save keeps only the looped music, and loading starts it from the beginning. With `Sound { resume: true, ..sound }` the sound comes back from where it was, looped or not: music stays on the beat and the tail of a bell is not cut.
