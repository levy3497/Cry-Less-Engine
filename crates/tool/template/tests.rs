//! Run with `cle test`. Each test plays a new game twice; 60 steps are one second.

use cryless::{Pos, play};

#[test]
fn w_walks_forward() {
    play(crate::game, |p| {
        p.hold(&["w"]);
        p.until("the player is 2.5 m ahead", 90, |p| {
            p.get::<Pos>("player").0[2] > 2.5
        });
    });
}
