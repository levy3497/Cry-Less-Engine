//! Help lines over a `shot`: what objects collide as, the way of walkers and
//! whatever the game draws with `World::line`.

use crate::World;
#[cfg(feature = "physics")]
use crate::physics::{Form, form};
#[cfg(feature = "physics")]
use crate::{Collider, Pos, Rotation};
use glam::Vec3;
#[cfg(feature = "physics")]
use rapier3d::parry::shape::SharedShape;
#[cfg(feature = "physics")]
use std::f32::consts::{PI, TAU};

pub(crate) type Line = ([Vec3; 2], [f32; 3]);

#[cfg(feature = "physics")]
const COLLIDER: [f32; 3] = [0.2, 1.0, 0.3];
#[cfg(feature = "paths")]
const PATH: [f32; 3] = [1.0, 0.85, 0.0];

impl World {
    /// A help line from `from` to `to`, such as a ray. It lasts one step and only a
    /// `shot` with `lines` shows it; a player never sees it.
    pub fn line(&mut self, from: [f32; 3], to: [f32; 3], color: [f32; 3]) {
        self.lines.push(([from.into(), to.into()], color));
    }
}

#[cfg(feature = "physics")]
/// Part of a circle around `center` in the plane of the unit axes `a` and `b`.
fn arc(
    out: &mut Vec<[Vec3; 2]>,
    center: Vec3,
    a: Vec3,
    b: Vec3,
    radius: f32,
    from: f32,
    turn: f32,
) {
    const PARTS: usize = 16;
    let at = |i: usize| {
        let angle = from + turn * i as f32 / PARTS as f32;
        center + (a * angle.cos() + b * angle.sin()) * radius
    };
    out.extend((0..PARTS).map(|i| [at(i), at(i + 1)]));
}

#[cfg(feature = "physics")]
/// The edges of a collider around its `Pos`, not yet turned.
fn edges(form: &Form) -> Vec<[Vec3; 2]> {
    let mut out = vec![];
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    match form {
        &Form::Collider(Collider::Box(size)) => {
            let half = Vec3::from(size) * 0.5;
            let corner = |i: usize| {
                half * Vec3::from([0, 1, 2].map(|k| if i >> k & 1 == 0 { -1.0 } else { 1.0 }))
            };
            for i in 0..8 {
                for axis in [1, 2, 4].into_iter().filter(|axis| i & axis == 0) {
                    out.push([corner(i), corner(i | axis)]);
                }
            }
        }
        &Form::Collider(Collider::Sphere(r)) => {
            for (a, b) in [(x, y), (y, z), (z, x)] {
                arc(&mut out, Vec3::ZERO, a, b, r, 0.0, TAU);
            }
        }
        &Form::Collider(Collider::Capsule { radius, height }) => {
            let top = y * (height * 0.5 - radius).max(0.0);
            arc(&mut out, top, x, z, radius, 0.0, TAU);
            arc(&mut out, -top, x, z, radius, 0.0, TAU);
            for side in [x, z] {
                arc(&mut out, top, side, y, radius, 0.0, PI);
                arc(&mut out, -top, side, y, radius, PI, PI);
            }
            for side in [x, -x, z, -z] {
                out.push([top + side * radius, -top + side * radius]);
            }
        }
        &Form::Collider(Collider::Cylinder { radius, height }) => {
            let top = y * (height * 0.5);
            arc(&mut out, top, x, z, radius, 0.0, TAU);
            arc(&mut out, -top, x, z, radius, 0.0, TAU);
            for side in [x, -x, z, -z] {
                out.push([top + side * radius, -top + side * radius]);
            }
        }
        Form::Model {
            triangles,
            scale,
            offset,
            hull,
        } => {
            let corners = Form::corners(triangles, *scale, *offset);
            let point = |p: rapier3d::prelude::Vector| Vec3::from(p.to_array());
            let wrapped = hull.then(|| SharedShape::convex_hull(&corners)).flatten();
            match wrapped.as_ref().and_then(|s| s.as_convex_polyhedron()) {
                Some(shape) => out.extend(
                    shape
                        .edges()
                        .iter()
                        .map(|edge| edge.vertices.map(|i| point(shape.points()[i as usize]))),
                ),
                None => {
                    for t in corners.as_chunks::<3>().0 {
                        out.extend(
                            [(0, 1), (1, 2), (2, 0)].map(|(a, b)| [point(t[a]), point(t[b])]),
                        );
                    }
                }
            }
        }
        // Its ground is what is drawn.
        _ => {}
    }
    out
}

/// Every help line of this moment.
pub(crate) fn help(w: &World) -> Vec<Line> {
    let mut out = vec![];
    #[cfg(feature = "physics")]
    for (id, collider) in w.each::<Collider>() {
        let (false, Some(Pos(at)), Some(form)) = (w.hides(id), w.get::<Pos>(id), form(w, collider))
        else {
            continue;
        };
        let turn = w.get::<Rotation>(id).unwrap_or_default().quat();
        let place = |p: Vec3| turn * p + Vec3::from(at);
        out.extend(edges(&form).into_iter().map(|e| (e.map(place), COLLIDER)));
    }
    #[cfg(feature = "paths")]
    for (id, follow) in w.each::<crate::Follow>() {
        let (false, Some(Pos(at))) = (w.hides(id), w.get::<Pos>(id)) else {
            continue;
        };
        let mut from = Vec3::from(at);
        for to in follow.path.iter().map(|&p| Vec3::from(p)) {
            out.push(([from, to], PATH));
            from = to;
        }
    }
    out.extend(&w.lines);
    out
}

/// Draws over RGBA pixels, cutting to the frame first.
pub(crate) fn draw(
    pixels: &mut [u8],
    (width, height): (u32, u32),
    [a, b]: [[f32; 2]; 2],
    color: [f32; 3],
) {
    // f64: a segment cut at the near plane can reach very far off the frame.
    let (a, b) = (a.map(f64::from), b.map(f64::from));
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (axis, size) in [(0, width), (1, height)] {
        let far = f64::from(size) - 1.0;
        for (p, q) in [(-d[axis], a[axis]), (d[axis], far - a[axis])] {
            if p < 0.0 {
                from = from.max(q / p);
            } else if p > 0.0 {
                to = to.min(q / p);
            } else if q < 0.0 {
                return;
            }
        }
    }
    if from > to || !(d[0] + d[1]).is_finite() {
        return;
    }
    let ink = color.map(|v| (v * 255.0) as u8);
    let steps = (d[0].abs().max(d[1].abs()) * (to - from)).ceil().max(1.0) as u32;
    for i in 0..=steps {
        let t = from + (to - from) * f64::from(i) / f64::from(steps);
        let x = ((a[0] + d[0] * t).round() as u32).min(width - 1);
        let y = ((a[1] + d[1] * t).round() as u32).min(height - 1);
        let at = (y * width + x) as usize * 4;
        pixels[at..at + 3].copy_from_slice(&ink);
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use serde_json::json;

    fn yard() -> Game {
        Game::new().setup(|w| {
            crate::lit(w);
            w.spawn((
                Name("box".into()),
                Pos::default(),
                Shape::Box([1.0; 3]),
                Collider::Box([1.0; 3]),
            ));
        })
    }

    #[test]
    fn set_changes_one_field_and_nothing_when_it_fails() {
        let mut g = yard();
        let set = |g: &mut Game, field: &str, value: serde_json::Value| {
            g.handle(&json!({"op":"set","name":"box","field":field,"value":value}))
        };
        assert_eq!(
            set(&mut g, "Pos.1", json!(2))["objects"][0]["Pos"],
            json!([0.0, 2.0, 0.0])
        );
        assert!(set(&mut g, "Color", json!([1, 0, 0]))["objects"].is_array());
        for (field, value) in [("Pos.7", json!(1)), ("Pos", json!("up")), ("Fly", json!(1))] {
            assert!(set(&mut g, field, value)["error"].is_string(), "{field}");
        }
        let object = g.handle(&json!({"op":"query"}))["objects"][0].take();
        assert_eq!(object["Pos"], json!([0.0, 2.0, 0.0]));
    }

    #[test]
    fn help_lines_follow_the_collider_and_last_one_step() {
        let mut g = yard().tick(|w| {
            if w.tick() == 1 {
                w.line([0.0; 3], [1.0; 3], [1.0; 3]);
                w.log(Level::Warn, "here");
            }
        });
        let reply = g.handle(&json!({"op":"step","n":1}));
        assert_eq!(reply["events"][0]["log"], "warn");
        assert!(
            reply["events"][0]["at"]
                .as_str()
                .unwrap()
                .contains("lines.rs:")
        );
        assert_eq!(super::help(&g.world).len(), 13);
        g.handle(&json!({"op":"step","n":1}));
        assert_eq!(super::help(&g.world).len(), 12);
    }

    #[test]
    fn a_line_leaving_the_frame_is_cut() {
        let mut pixels = vec![0; 4 * 4 * 4];
        super::draw(&mut pixels, (4, 4), [[-1e9, 1.0], [1e9, 1.0]], [1.0; 3]);
        let lit: Vec<usize> = (0..16).filter(|i| pixels[i * 4] == 255).collect();
        assert_eq!(lit, [4, 5, 6, 7]);
        super::draw(&mut pixels, (4, 4), [[f32::NAN, 0.0], [1.0, 1.0]], [1.0; 3]);
    }

    #[test]
    #[ignore = "needs a GPU"]
    fn shot_of_one_object_keeps_the_camera_and_draws_the_lines() {
        let mut g = yard().setup(|w| {
            w.spawn((
                Name("wall".into()),
                Pos([0.0, 0.0, -2.0]),
                Shape::Box([9.0, 9.0, 0.5]),
                Color([1.0, 0.0, 0.0]),
            ));
        });
        let before = g.world.camera.eye;
        let path = std::env::temp_dir().join(format!("cle-one-{}.png", std::process::id()));
        let reply = g.handle(&json!({"op":"shot","name":"box","lines":true,"path":path}));
        assert!(reply["error"].is_null(), "{reply}");
        assert_eq!((g.world.camera.eye, g.world.only), (before, None));
        let mut reader =
            png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()))
                .read_info()
                .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        std::fs::remove_file(path).unwrap();
        let has = |ink: fn(&[u8]) -> bool| pixels.chunks(4).any(ink);
        assert!(has(|p| p[..3] == [51, 255, 76]), "no help line");
        assert!(!has(|p| p[0] > 100 && p[1] < 20), "the wall shows");
    }
}
