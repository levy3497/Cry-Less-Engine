## Input and camera

```rust
use cryless::{Id, Pos, Walker, World};

/// Keys, speed, jump and the camera's place (`from`, relative to the character) belong to the game.
/// `keys`: forward, back, left and right.
fn control(w: &mut World, player: Id, keys: [&str; 4], speed: f32, jump: f32, from: [f32; 3]) {
    let axis = |plus, minus| f32::from(w.pressed(plus)) - f32::from(w.pressed(minus));
    // Holds for a camera looking along +Z: screen right is -X. From another side, rotate the axes.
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

/// What is under the cursor when the player clicks.
fn clicked(w: &World) -> Option<Id> {
    let (from, to) = w.camera_ray(w.cursor()); // inverse: `screen_point`
    w.just_pressed("mouse1").then(|| w.ray(from, to, None))?.map(|hit| hit.id)
}
```

- Names: letters and digits, `space`, `enter`, `escape`, `tab`, `backspace`, `delete`, `home`, `end`, `shift`, `control`, `alt`, `insert`, `pageup`, `pagedown`, `f1` to `f12`, `up`, `down`, `left`, `right`, `mouse1` (left), `mouse2` (right), `mouse3` (middle), `mouse4` and `mouse5` (side). Others do not arrive.
- `click("name")` also clicks on an object of the scene.
- The name is the letter without Shift. For walking, use `at:w`, `at:a`, `at:s`, `at:d` (position on the American keyboard).
- `w.just_released(name)` says it was let go (a bow). `w.presses()` lists what was pressed in this step, to rebind keys.
- `w.set_cursor_shape(Cursor::Hand)`: `Arrow`, `Hand`, `Crosshair`, `Text`, `Move`, `Hidden`. Your own image: `w.set_cursor_image(png, [x, y])`, where `[x, y]` is the pixel that points.
- Controller: `features = ["gamepad"]` on `cryless` in `Cargo.toml`. `pressed("pad_south")` (the A), `pad_east`, `pad_west`, `pad_north`, `pad_up/down/left/right`, `pad_l1/l2/l3`, `pad_r1/r2/r3`, `pad_start`, `pad_select`; `w.left_stick()`, `w.right_stick()` (right and up); `w.rumble(strength, seconds)`, `w.using_gamepad()`.
- `w.set_frame_limit(30)`: fewer frames; 0 follows the screen.
- A camera following from behind is only one of the choices: there is also the still one, the one from above, from the side and from the character's eyes. Decide by what the player needs to see.
- First person: `w.capture_cursor(true)` and `w.mouse_moved()`, in pixels. `w.wheel()` is the wheel. `w.cursor_captured()` is false while the player has freed the cursor: a good moment to pause.
- A camera that follows someone without going through walls, and walking where it looks: page `recipes`.

`Camera::orthographic(span)` is the straight camera, without perspective, for a view from above, from the side or isometric: `span` meters fit from the bottom to the top of the frame (`camera.span` changes it).
