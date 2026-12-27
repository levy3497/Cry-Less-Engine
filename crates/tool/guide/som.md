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

Som de mais de 10 s fica na memória como o arquivo e é aberto ao tocar; nada muda no código do jogo.

## Abafar, ecoar e mudar o tom

```rust
use cryless::{Bus, Sound, Voice, World};

/// O canal 0 é a mistura direta. Ponha em um canal (1 a 255) o que muda junto.
fn step_sound(w: &mut World, sound: Sound) -> Voice {
    let speed = w.random(0.9..1.1);
    w.play(Sound { bus: 1, speed, ..sound })
}

/// Vale também para o que já está tocando, sem recomeçar.
fn dive(w: &mut World, under: bool) {
    let low_pass = if under { 400.0 } else { 0.0 }; // hertz; 0 desliga
    w.set_bus(1, Bus { low_pass, reverb: 0.0 }); // `reverb`: 0 nada, 1 só o eco
}

fn engine(w: &mut World, voice: Voice, throttle: f32) {
    w.set_speed(voice, 0.8 + throttle); // velocidade e tom juntos; 1 é o gravado
}
```

Para filtrar um som só, dê a ele um canal só dele. O canal é escolhido ao tocar (`Sound::bus`) e não muda depois. Os canais vão no save.

Um save guarda só as músicas em repetição, e carregar as recomeça do início. Com `Sound { resume: true, ..som }` o som volta de onde estava, repetido ou não: a música continua no compasso e a cauda de um sino não é cortada.
