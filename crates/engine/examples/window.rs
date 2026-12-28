//! Opens a real window, plays 30 steps and quits. It fails when no frame reached
//! the window. `ci/display.sh DISPLAY window` runs it.

use cryless_engine::{Color, Game, Light, Pos, Shape};

fn main() -> Result<(), String> {
    let frames = Game::new()
        .title("Cry Less Engine: window test")
        .window_size(320, 240)
        .setup(|w| {
            w.spawn((Pos::default(), Shape::Box([2.0; 3]), Color([0.9, 0.5, 0.2])));
            let light = Light {
                color: [1.0; 3],
                range: 8.0,
                shadow: false,
            };
            w.spawn((Pos([2.0, 3.0, -2.0]), light));
        })
        .tick(|w| {
            // Half of the frames drawn beside the game, and half after each step.
            w.multithread = w.tick() < 15;
            if w.tick() == 30 {
                w.quit();
            }
        })
        .play_in_window()?;
    if frames == 0 {
        return Err("the window closed without showing a frame".into());
    }
    println!("{frames} frames shown");
    Ok(())
}
