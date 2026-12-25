## Som

```rust
use cryless::{Sound, Voice, World};

/// WAV ou OGG.
fn music(w: &mut World) -> Voice {
    let sound = w.sound_file("music.ogg"); // no `setup`; guarde o `Sound` num componente
    w.finish_loading();
    w.play(Sound { looped: true, volume: 0.4, ..sound })
}

fn door(w: &mut World, sound: Sound, at: [f32; 3]) {
    w.play(Sound { at: Some(at), ..sound }); // mais longe da câmera, mais baixo
}

fn quieter(w: &mut World, voice: Voice) {
    w.set_volume(voice, 0.1); // também `move_sound` e `stop`; false se já acabou
}
```
