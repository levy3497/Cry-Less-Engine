## Receitas

Peças que servem a muitos gêneros. Elas mostram como as chamadas se juntam: números, teclas, cores e regras entram por parâmetro, e quem decide é o seu jogo. Nenhuma é o jeito certo; se o seu pede outra coisa, mude.

| Receita | Serve a |
| --- | --- |
| Câmera e andar | primeira ou terceira pessoa, vista de cima |
| Cursor no mundo | estratégia, apontar e clicar, tiro, construção |
| Grade sem física | turnos, tabuleiro, quebra-cabeça |
| Área que muda a regra | água, escada, gravidade baixa, lama |
| Efeito curto | impacto, explosão, coleta, magia |
| Texto aos poucos | diálogo, narração, terminal |
| Níveis de qualidade | qualquer jogo |

## Câmera e andar

Uma câmera só: com `distance` 0 é a dos olhos; longe, por trás; com `pitch` perto de 1.5, de cima. Parada ou de lado não precisa disto: escreva `eye` e `target` uma vez (`Camera::orthographic` para vista reta).

```rust
use cryless::{Id, Pos, Rotation, Walker, World};
use serde::{Deserialize, Serialize};

/// Giro e altura em radianos (positiva olha para baixo), distância em metros.
/// É um global: registre, ou o save falha.
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
struct View {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// `turn`: quanto girar neste passo, em radianos, do mouse, do controle ou de teclas.
/// `head`: altura do olhar acima do `Pos`.
fn follow_camera(w: &mut World, who: Id, turn: [f32; 2], head: f32) {
    let mut v: View = w.global().unwrap_or_default();
    v.yaw -= turn[0];
    v.pitch = (v.pitch + turn[1]).clamp(-1.5, 1.5);
    w.set_global(v);
    let Some(Pos([x, y, z])) = w.get(who) else { return };
    let at = [x, y + head, z];
    let ((s, c), (down, flat)) = (v.yaw.sin_cos(), v.pitch.sin_cos());
    let ahead = [s * flat, -down, c * flat];
    let along = |d: f32| std::array::from_fn(|i| at[i] + ahead[i] * d);
    if v.distance <= 0.0 {
        (w.camera.eye, w.camera.target) = (at, along(1.0));
        return;
    }
    // Uma bola, não um raio: a lente não entra na quina. Só para no que tem colisão.
    let hit = w.sweep(at, along(-v.distance), 0.2, Some(who));
    let free = hit.map_or(v.distance, |hit| hit.distance);
    (w.camera.eye, w.camera.target) = (along(-free), at);
}

/// Anda para onde a câmera olha. `keys`: frente, trás, esquerda e direita.
fn walk(w: &mut World, who: Id, keys: [&str; 4], speed: f32) {
    let v: View = w.global().unwrap_or_default();
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    let [x, y] = w.left_stick();
    let (side, ahead) = (axis(keys[3], keys[2]) + x, axis(keys[0], keys[1]) + y);
    let scale = speed / side.hypot(ahead).max(1.0); // na diagonal não corre mais
    let (s, c) = v.yaw.sin_cos();
    let (x, z) = ((s * ahead - c * side) * scale, (c * ahead + s * side) * scale);
    let Some(mut walker) = w.get::<Walker>(who) else { return };
    walker.velocity = [x, walker.velocity[1], z];
    w.set(who, walker);
    if x != 0.0 || z != 0.0 {
        w.set(who, Rotation([0.0, x.atan2(z).to_degrees(), 0.0])); // a frente é +Z
    }
}
```

Use com `tick_unpaused`. Para girar com o mouse, `w.capture_cursor(true)` e `turn` de `w.mouse_moved()` vezes a sensibilidade. `sweep` é da feature `physics`.

## Cursor no mundo

```rust
use cryless::{Follow, Hit, Id, World};

/// O que está sob o cursor, ou sob o meio da tela com `[0.5, 0.5]` (mira).
/// `skip`: quem atira, para o raio não parar nele.
fn under(w: &World, at: [f32; 2], skip: Option<Id>) -> Option<Hit> {
    let (from, to) = w.camera_ray(at);
    w.ray(from, to, skip)
}

/// Manda uma unidade com `Follow` até onde o jogador clicou.
fn order(w: &mut World, unit: Id, button: &str) {
    if !w.just_pressed(button) {
        return;
    }
    let (Some(hit), Some(mut follow)) = (under(w, w.cursor(), Some(unit)), w.get::<Follow>(unit))
    else {
        return;
    };
    follow.to = hit.point;
    w.set(unit, follow);
}
```

O raio só acerta o que tem colisão. Para um rótulo em cima de um objeto, o caminho inverso é `screen_point`.

## Grade sem física

Turnos e tabuleiro não precisam de física: a regra vive em componentes, e a casa sob o cursor é uma conta.

```rust
use cryless::World;

/// A casa de lado `size` sob o cursor, num chão em `height`. Nada se a câmera não o vê.
fn cell(w: &World, size: f32, height: f32) -> Option<[i32; 2]> {
    let (from, to) = w.camera_ray(w.cursor());
    let t = (height - from[1]) / (to[1] - from[1]);
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let at = |i: usize| ((from[i] + (to[i] - from[i]) * t) / size).floor() as i32;
    Some([at(0), at(2)])
}
```

## Área que muda a regra

Um `Sensor` diz quem está dentro; o que muda é do jogo. Na água ou numa escada: sem queda, e a velocidade vertical vem das teclas.

```rust
use cryless::{Fall, Id, Walker, World};

/// `fall`: quanto da gravidade vale dentro (0 flutua). `rise`: velocidade para cima, se houver.
fn zone(w: &mut World, area: Id, who: Id, fall: f32, rise: Option<f32>) {
    if !w.touching(area).contains(&who) {
        w.remove::<Fall>(who);
        return;
    }
    w.set(who, Fall(fall));
    if let (Some(rise), Some(mut walker)) = (rise, w.get::<Walker>(who)) {
        walker.velocity[1] = rise;
        w.set(who, walker);
    }
}
```

A aparência é à parte: água é um `Shape` com `Opacity` e `load_surface` com `as_water` (página `visual`).

## Efeito curto

As partículas são calculadas do relógio e saem do lugar onde o objeto está **agora**:

- Um emissor novo já aparece com partículas de todas as idades, e tirá-lo apaga todas na hora. Um efeito curto é um objeto de vida curta.
- Mover o emissor arrasta as que já saíram. Marca que fica para trás é um objeto por vez, não um emissor em quem anda.
- O que é contínuo e parado (chuva, fumaça, chama) é um emissor que fica.

```rust
use cryless::{Particles, Pos, World};
use serde::{Deserialize, Serialize};

/// O passo em que some. Registre o componente, para o save.
#[derive(Clone, Serialize, Deserialize)]
struct Until(u64);

/// A forma, a cor e a força são de quem chama.
fn burst(w: &mut World, at: [f32; 3], particles: Particles, steps: u64) {
    let until = Until(w.tick() + steps);
    w.spawn((Pos(at), particles, until));
}

fn expire(w: &mut World) {
    for (id, Until(tick)) in w.each::<Until>() {
        if w.tick() >= tick {
            w.despawn(id);
        }
    }
}
```

## Texto aos poucos

```rust
use cryless::{Sound, World, egui};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
struct Typing {
    text: String,
    shown: f32,
}

/// `next` completa o texto e depois fecha. `beep`: som por letra, se o jogo quiser.
fn typing(w: &mut World, next: &str, per_second: f32, beep: Option<Sound>) {
    let Some(mut t) = w.global::<Typing>() else { return };
    let (total, before) = (t.text.chars().count(), t.shown as usize);
    t.shown += w.delta() * per_second;
    if w.just_pressed(next) {
        if before >= total {
            w.remove_global::<Typing>();
            return;
        }
        t.shown = total as f32;
    } else if let Some(beep) = beep {
        let new = before < total && t.shown as usize > before;
        if new && t.text.chars().nth(before).is_some_and(char::is_alphanumeric) {
            w.play(beep);
        }
    }
    let line: String = t.text.chars().take(t.shown as usize).collect();
    // Onde fica e que cara tem é do seu jogo: veja `menus`.
    egui::Area::new(egui::Id::unique("typing")).show(&w.ui(), |ui| ui.label(line));
    w.set_global(t);
}
```

## Níveis de qualidade

Os efeitos são campos de `w.sky` e `w.shadows`: o nível é um global seu, e `Game::options` o lembra.

```rust
use cryless::{Game, World};
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Serialize, Deserialize)]
struct Quality(usize);

/// Cada nível é uma função do jogo que escreve o céu e a sombra.
fn apply(w: &mut World, levels: &[fn(&mut World)]) {
    let Quality(level) = w.global().unwrap_or_default();
    if let Some(write) = levels.get(level) {
        write(w);
    }
}

fn game(levels: &'static [fn(&mut World)]) -> Game {
    Game::new()
        .saves("meu-jogo")
        .register::<Quality>()
        .options::<Quality>()
        .tick(move |w| apply(w, levels))
}
```

Quem escreve o céu num `tick` vence o `set` ao vivo: ache os valores antes de prendê-los numa função assim.
