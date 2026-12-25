## Entrada e câmera

```rust
use cryless::{Id, Pos, Walker, World};

fn control(w: &mut World, player: Id) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // A câmera olha para +Z, então a direita da tela é -X.
    let (x, z) = (axis("a", "d"), axis("w", "s"));
    let Some(mut walker) = w.get::<Walker>(player) else { return };
    walker.velocity = [x * 4.0, walker.velocity[1], z * 4.0];
    if w.just_pressed("space") && walker.grounded {
        walker.velocity[1] = 5.0;
    }
    w.set(player, walker);
    if let Some(Pos([x, y, z])) = w.get(player) {
        w.camera.eye = [x, y + 6.0, z - 8.0];
        w.camera.target = [x, y, z];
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
- Primeira pessoa: `w.capture_cursor(true)` e `w.mouse_moved()`, em pixels. `w.wheel()` é a roda.

`Camera::orthographic(12.0)` é a câmera reta, sem perspectiva, para vista de cima, de lado ou isométrica: cabem 12 m de baixo a cima do quadro (`camera.span` muda).
