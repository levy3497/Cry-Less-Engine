## Entrada e câmera

```rust
use cryless::{Id, Pos, Walker, World};

/// Teclas, velocidade, pulo e o lugar da câmera (`from`, a partir do personagem) são do jogo.
/// `keys`: frente, trás, esquerda e direita.
fn control(w: &mut World, player: Id, keys: [&str; 4], speed: f32, jump: f32, from: [f32; 3]) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // Vale para a câmera que olha para +Z: a direita da tela é -X. De outro lado, gire os eixos.
    let (x, z) = (axis(keys[2], keys[3]), axis(keys[0], keys[1]));
    let Some(mut walker) = w.get::<Walker>(player) else { return };
    walker.velocity = [x * speed, walker.velocity[1], z * speed];
    if w.just_pressed("space") && walker.grounded {
        walker.velocity[1] = jump;
    }
    w.set(player, walker);
    if let Some(Pos(at)) = w.get(player) {
        w.camera.eye = std::array::from_fn(|i| at[i] + from[i]);
        w.camera.target = at;
    }
}

/// O que está sob o cursor quando o jogador clica.
fn clicked(w: &World) -> Option<Id> {
    let (from, to) = w.camera_ray(w.cursor()); // inverso: `screen_point`
    w.just_pressed("mouse1").then(|| w.ray(from, to, None))?.map(|hit| hit.id)
}
```

- Nomes: letras e números, `space`, `enter`, `escape`, `tab`, `backspace`, `delete`, `home`, `end`, `shift`, `control`, `alt`, `insert`, `pageup`, `pagedown`, `f1` a `f12`, `up`, `down`, `left`, `right`, `mouse1` (esquerdo), `mouse2` (direito), `mouse3` (meio), `mouse4` e `mouse5` (laterais). Outras não chegam.
- `click("nome")` também clica num objeto da cena.
- O nome é a letra sem Shift. Para andar, use `at:w`, `at:a`, `at:s`, `at:d` (posição no teclado americano).
- `w.just_released(nome)` diz que soltou (arco). `w.presses()` lista o apertado neste passo, para trocar teclas.
- `w.set_cursor_shape(Cursor::Hand)`: `Arrow`, `Hand`, `Crosshair`, `Text`, `Move`, `Hidden`. Imagem própria: `w.set_cursor_image(png, [x, y])`, onde `[x, y]` é o pixel que aponta.
- Controle: `features = ["gamepad"]` no `cryless` do `Cargo.toml`. `pressed("pad_south")` (o A), `pad_east`, `pad_west`, `pad_north`, `pad_up/down/left/right`, `pad_l1/l2/l3`, `pad_r1/r2/r3`, `pad_start`, `pad_select`; `w.left_stick()`, `w.right_stick()` (direita e cima); `w.rumble(força, segundos)`, `w.using_gamepad()`.
- `w.set_frame_limit(30)`: menos quadros; 0 segue a tela.
- Câmera seguindo por trás é só uma das escolhas: há também a parada, a de cima, a de lado e a dos olhos do personagem. Decida pelo que o jogador precisa ver.
- Primeira pessoa: `w.capture_cursor(true)` e `w.mouse_moved()`, em pixels. `w.wheel()` é a roda. `w.cursor_captured()` é falso enquanto o jogador soltou o cursor: boa hora para pausar.
- Câmera que gira em volta do personagem, sem atravessar parede, e andar para onde ela olha: página `receitas`.

`Camera::orthographic(span)` é a câmera reta, sem perspectiva, para vista de cima, de lado ou isométrica: cabem `span` metros de baixo a cima do quadro (`camera.span` muda).
