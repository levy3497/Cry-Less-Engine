## Receitas

Pedidos comuns que pedem várias peças juntas. Copie as chamadas; números, teclas e cores são do seu jogo.

## Câmera atrás que não atravessa parede, e andar para onde ela olha

```rust
use cryless::{Id, Pos, Rotation, Walker, World};
use serde::{Deserialize, Serialize};

/// Giro e altura em radianos, distância em metros. É um global: registre, ou o save falha.
#[derive(Clone, Copy, Serialize, Deserialize)]
struct View {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

fn start() -> View {
    View { yaw: 0.0, pitch: 0.4, distance: 6.0 }
}

fn orbit(w: &mut World, player: Id, sens: f32) {
    let mut v: View = w.global().unwrap_or_else(start);
    let ([dx, dy], [sx, sy]) = (w.mouse_moved(), w.right_stick());
    v.yaw -= dx * sens + sx * 0.04;
    v.pitch = (v.pitch + dy * sens - sy * 0.03).clamp(-0.2, 1.3);
    v.distance = (v.distance - w.wheel() * 0.5).clamp(2.0, 12.0);
    w.set_global(v);
    let Some(Pos([x, y, z])) = w.get(player) else { return };
    let target = [x, y + 0.5, z];
    let ((s, c), (up, flat)) = (v.yaw.sin_cos(), v.pitch.sin_cos());
    let way = [-s * flat, up, -c * flat];
    let eye = std::array::from_fn(|i| target[i] + way[i] * v.distance);
    // Uma bola, não um raio: a lente não entra na quina. Só para no que tem colisão.
    let free = w.sweep(target, eye, 0.2, Some(player)).map_or(v.distance, |hit| hit.distance);
    w.camera.eye = std::array::from_fn(|i| target[i] + way[i] * free);
    w.camera.target = target;
}

fn walk(w: &mut World, player: Id, speed: f32) {
    let v: View = w.global().unwrap_or_else(start);
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let [x, y] = w.left_stick();
    let (side, ahead) = (axis("at:d", "at:a") + x, axis("at:w", "at:s") + y);
    let scale = speed / side.hypot(ahead).max(1.0); // na diagonal não corre mais
    let (s, c) = v.yaw.sin_cos();
    let (x, z) = ((s * ahead - c * side) * scale, (c * ahead + s * side) * scale);
    let Some(mut walker) = w.get::<Walker>(player) else { return };
    walker.velocity = [x, walker.velocity[1], z];
    w.set(player, walker);
    if x != 0.0 || z != 0.0 {
        w.set(player, Rotation([0.0, x.atan2(z).to_degrees(), 0.0])); // a frente é +Z
    }
}
```

Ponha com `tick_unpaused`, `walk` e depois `orbit`, e no `setup` chame `w.capture_cursor(true)`. `sweep` é da feature `physics`.

## Água, e nadar nela

A água é desenho: não tem colisão. Quem nada é o jogo, com um `Sensor` no volume dela.

```rust
use cryless::{Collider, Color, Fall, Id, Opacity, Pos, Sensor, Shape, Surfaced, Walker, World};

const WATER: &str = "fn surface(at: Point, base: Surface) -> Surface { return as_water(at, base); }";

/// `at` é o centro do volume; o fundo é um `Solid` seu, mais abaixo.
fn lake(w: &mut World, at: [f32; 3], size: [f32; 3]) -> Id {
    let surface = w.load_surface(WATER);
    let look = (Shape::Box(size), Color([0.1, 0.35, 0.5]), Opacity(0.7));
    let water = Surfaced { surface, values: [0.0; 4] };
    w.spawn((Pos(at), look.0, look.1, look.2, water, Collider::Box(size), Sensor))
}

/// Dentro da água o personagem não cai, e sobe ou desce com as teclas do jogo.
fn swim(w: &mut World, lake: Id, player: Id, up: f32) {
    if !w.touching(lake).contains(&player) {
        w.remove::<Fall>(player);
        return;
    }
    w.set(player, Fall(0.0));
    if let Some(mut walker) = w.get::<Walker>(player) {
        walker.velocity[1] = up;
        w.set(player, walker);
    }
}
```

Reflexo é `sky.reflections` (feature `effects`). Respingo ao entrar: veja abaixo.

## Respingo, poeira dos passos e outros sopros

As partículas são calculadas do relógio e saem do lugar onde o objeto está **agora**. Disso saem três regras:

- Um emissor novo já aparece com partículas de todas as idades, e tirá-lo apaga todas na hora. Um sopro é um objeto de vida curta.
- Mover o emissor arrasta as que já saíram. Rastro que fica no chão é um objeto por passo, não um emissor no personagem.
- Fumaça, chuva e vaga-lumes são um emissor parado que fica.

```rust
use cryless::{Particles, Pos, World};
use serde::{Deserialize, Serialize};

/// O passo em que some. Registre o componente, para o save.
#[derive(Clone, Serialize, Deserialize)]
struct Until(u64);

fn burst(w: &mut World, at: [f32; 3], color: [f32; 3]) {
    let drops = Particles {
        rate: 120.0,
        life: 0.4,
        velocity: [0.0, 2.0, 0.0],
        spread: 1.5,
        fall: 9.8,
        size: 0.06,
        end: 0.0,
        color,
        image: None,
        spin: 0.0,
        add: false,
    };
    let until = Until(w.tick() + 18);
    w.spawn((Pos(at), drops, until));
}

fn expire(w: &mut World) {
    for (id, Until(tick)) in w.each::<Until>() {
        if w.tick() >= tick {
            w.despawn(id);
        }
    }
}
```

## Fala letra por letra

```rust
use cryless::{Sound, World, egui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Speech {
    text: String,
    shown: f32,
}

/// Uma batida por letra; espaço e pontuação sem som. `enter` completa a frase e depois fecha.
fn speak(w: &mut World, beep: Sound, per_second: f32) {
    let Some(mut s) = w.global::<Speech>() else { return };
    let (total, before) = (s.text.chars().count(), s.shown as usize);
    s.shown += w.delta() * per_second;
    if w.just_pressed("enter") {
        if before >= total {
            w.remove_global::<Speech>();
            return;
        }
        s.shown = total as f32;
    } else if before < total && s.shown as usize > before {
        if s.text.chars().nth(before).is_some_and(char::is_alphanumeric) {
            w.play(beep);
        }
    }
    let line: String = s.text.chars().take(s.shown as usize).collect();
    egui::Area::new(egui::Id::unique("fala"))
        .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -24.0])
        .show(&w.ui(), |ui| ui.label(line));
    w.set_global(s);
}
```

A caixa, a fonte e o retrato são o seu desenho: veja `menus`.

## Opção Bonito / Leve

Os efeitos são campos de `w.sky`: a opção é um global seu e uma função que escreve o céu. `Game::options` a lembra.

```rust
use cryless::{Game, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Look {
    pretty: bool,
}

fn apply(w: &mut World) {
    let pretty = w.global::<Look>().unwrap_or_default().pretty;
    w.sky.taa = pretty;
    w.sky.smooth = !pretty;
    w.sky.soft = if pretty { 1.0 } else { 0.0 };
    w.sky.bloom = if pretty { 0.3 } else { 0.0 };
    w.shadows = if pretty { 30.0 } else { 15.0 };
}

fn game() -> Game {
    Game::new().saves("meu-jogo").register::<Look>().options::<Look>().tick(apply)
}
```

Quem escreve o céu num `tick` vence o `set` ao vivo: ache os valores antes de prendê-los numa função assim.
