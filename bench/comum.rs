//! Escondido de quem faz o jogo: entra no projeto só na correção.
#![allow(dead_code)]

use cryless::{Name, Play, Pos, play};

fn at(p: &mut Play, name: &str) -> [f32; 3] {
    p.get::<Pos>(name).0
}

fn count(p: &mut Play, name: &str) -> usize {
    let all = p.world().each::<Name>();
    all.iter().filter(|(_, n)| n.0 == name).count()
}

/// Se a tela diz exatamente isto, num menu ou num `Text`.
fn reads(p: &mut Play, text: &str) -> bool {
    if p.shows(text) {
        return true;
    }
    let state = p.query();
    let objects = state["objects"].as_array().cloned().unwrap_or_default();
    objects.iter().any(|o| o["Text"]["text"] == text)
}

/// Segura as teclas que levam o jogador para lá.
fn steer(p: &mut Play, to: [f32; 2]) {
    let [x, _, z] = at(p, "player");
    let mut keys = vec![];
    for (gap, plus, minus) in [(to[0] - x, "a", "d"), (to[1] - z, "w", "s")] {
        if gap > 0.1 {
            keys.push(plus);
        } else if gap < -0.1 {
            keys.push(minus);
        }
    }
    p.hold(&keys);
}

fn walk_to(p: &mut Play, to: [f32; 2]) {
    p.until("o jogador chegar", 900, |p| {
        let [x, _, z] = at(p, "player");
        if (x - to[0]).hypot(z - to[1]) < 0.3 {
            p.hold(&[]);
            return true;
        }
        steer(p, to);
        false
    });
}
