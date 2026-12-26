//! Models whose bones go where other objects are: a character that falls limp.

use crate::{Id, Model, World};
use glam::Mat4;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Takes bones of a `Model` along with this object; the bones under them follow, and
/// the clip moves the others. `World::ragdoll` makes these. Without them the clip has
/// the model again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Limb {
    /// The object with the `Model`. When it goes, so does this one.
    pub of: Id,
    /// Of each bone, its place in the file and its matrix seen from this object.
    pub bones: Vec<(usize, [f32; 16])>,
}

/// A bone and where it is.
pub(crate) type Held = (usize, Mat4);

/// The bones that objects hold, in the world, by the object of their model.
pub(crate) fn held(w: &World) -> BTreeMap<Id, Vec<Held>> {
    let mut all: BTreeMap<Id, Vec<Held>> = BTreeMap::new();
    for (id, limb) in w.each::<Limb>() {
        let crate::Pos(at) = w.get(id).unwrap_or_default();
        let turn = w.get::<crate::Rotation>(id).unwrap_or_default().quat();
        let place = Mat4::from_rotation_translation(turn, at.into());
        let bones = limb.bones.iter();
        all.entry(limb.of)
            .or_default()
            .extend(bones.map(|(bone, from)| (*bone, place * Mat4::from_cols_array(from))));
    }
    all
}

/// Those of one model, as seen from `place`, where the model is drawn.
pub(crate) fn inside(held: Option<&Vec<Held>>, place: Mat4) -> Vec<Held> {
    let Some(held) = held else { return vec![] };
    let into = place.inverse();
    let bones = held.iter().map(|(bone, at)| (*bone, into * *at));
    bones.filter(|(_, at)| at.is_finite()).collect()
}

/// The same for a single look at one object.
pub(crate) fn of(w: &World, id: Id, model: &Model) -> Vec<Held> {
    inside(held(w).get(&id), w.place(id, model))
}

#[cfg(feature = "physics")]
pub(crate) use limp::step;

#[cfg(feature = "physics")]
mod limp {
    use super::Limb;
    use crate::model::Asset;
    use crate::{
        Body, Carry, Collider, Groups, Hold, Id, Joint, Model, Name, Pos, Rotation, Sensor, Solid,
        Walker, World,
    };
    use glam::{Mat4, Quat, Vec3};
    use std::f32::consts::FRAC_PI_2;

    /// A bone smaller than this share of the model goes with the one above it.
    const LEAST: f32 = 0.08;
    /// Limbs are in this group and do not collide with it: neighbors overlap.
    const LIMBS: u32 = 1 << 31;

    /// A bone that gets a body, in the world.
    struct Piece {
        bone: usize,
        /// The piece that it hangs from.
        parent: Option<usize>,
        /// Where the two meet.
        joint: Vec3,
        at: Vec3,
        turn: Quat,
        /// Along its own Y it is the longest.
        size: Vec3,
        /// Every bone that it takes along.
        takes: Vec<usize>,
    }

    fn sides(points: &[Vec3]) -> [Vec3; 2] {
        let start = [Vec3::MAX, Vec3::MIN];
        let grow = |[low, high]: [Vec3; 2], p: &Vec3| [low.min(*p), high.max(*p)];
        points.iter().fold(start, grow)
    }

    /// The body of each large enough bone, those above first, and where all bones are.
    fn pieces(asset: &Asset, model: &Model, place: Mat4) -> (Vec<Piece>, Vec<Mat4>) {
        let (bones, mut flesh) = asset.flesh(model);
        let bones: Vec<Mat4> = bones.into_iter().map(|m| place * m).collect();
        for p in flesh.iter_mut().flatten() {
            *p = place.transform_point3(*p);
        }
        let long = |[low, high]: [Vec3; 2]| (high - low).length();
        let whole = long(sides(&flesh.concat()));
        for &(bone, parent) in asset.order.iter().rev() {
            let small = !flesh[bone].is_empty() && long(sides(&flesh[bone])) < LEAST * whole;
            if let Some(parent) = parent.filter(|_| small) {
                let points = std::mem::take(&mut flesh[bone]);
                flesh[parent].extend(points);
            }
        }
        let mut pieces: Vec<Piece> = vec![];
        // Of each bone, the piece that moves it.
        let mut moved: Vec<Option<usize>> = vec![None; bones.len()];
        let mut loose = vec![];
        for &(bone, above) in &asset.order {
            let parent = above.and_then(|bone| moved[bone]);
            moved[bone] = parent;
            if flesh[bone].is_empty() {
                if parent.is_none() {
                    loose.push(bone);
                }
                continue;
            }
            let (_, turn, joint) = bones[bone].to_scale_rotation_translation();
            let turn = Some(turn).filter(|q| q.is_finite()).unwrap_or_default();
            let near: Vec<Vec3> = flesh[bone]
                .iter()
                .map(|p| turn.inverse() * (*p - joint))
                .collect();
            let [low, high] = sides(&near);
            let size = (high - low).max(Vec3::splat(whole * 0.01));
            let (stand, size) = if size.y >= size.x.max(size.z) {
                (Quat::IDENTITY, size)
            } else if size.x >= size.z {
                let stand = Quat::from_rotation_z(-FRAC_PI_2);
                (stand, Vec3::new(size.y, size.x, size.z))
            } else {
                let stand = Quat::from_rotation_x(FRAC_PI_2);
                (stand, Vec3::new(size.x, size.z, size.y))
            };
            moved[bone] = Some(pieces.len());
            pieces.push(Piece {
                bone,
                // What hangs from nothing goes with the first one.
                parent: parent.or((!pieces.is_empty()).then_some(0)),
                joint,
                at: joint + turn * ((low + high) / 2.0),
                turn: (turn * stand).normalize(),
                size,
                takes: vec![bone],
            });
        }
        if let Some(first) = pieces.first_mut() {
            first.takes.extend(loose);
        }
        (pieces, bones)
    }

    impl World {
        /// Lets the model of an object fall limp from the pose it is in: one `Body` for
        /// each large bone, held by `Joint`s, sharing `mass`. The object keeps its
        /// `Model` and loses what else made it move or collide. Answers the new
        /// objects, named after the bones, the root first; none without a model. When
        /// it is already limp, those that it has. Despawn them to end it.
        pub fn ragdoll(&mut self, id: Id, mass: f32) -> Vec<Id> {
            let limbs = self.each::<Limb>().into_iter();
            let old: Vec<Id> = limbs.filter(|(_, l)| l.of == id).map(|l| l.0).collect();
            let model = self.get::<Model>(id).filter(|_| self.has::<Pos>(id));
            let Some(mut model) = model else { return old };
            let Some(asset) = self.asset(&model).cloned() else {
                return old;
            };
            if !old.is_empty() || !mass.is_finite() || mass <= 0.0 {
                return old;
            }
            let (pieces, bones) = pieces(&asset, &model, self.place(id, &model));
            let large = |p: &Piece| p.size.element_product();
            let largest = pieces.iter().map(large).fold(0.0, f32::max);
            // A very light limb would stretch its joint.
            let share = |p: &Piece| large(p).max(largest * 0.1);
            let shares: f32 = pieces.iter().map(share).sum();
            let tall = pieces.iter().map(|p| p.size.y).fold(0.0, f32::max);
            let mask = self.get::<Groups>(id).unwrap_or_default().mask & !LIMBS;
            let mut made: Vec<Id> = vec![];
            for piece in &pieces {
                let Vec3 { x, y, z } = piece.size;
                let collider = if x.max(z) <= x.min(z) * 1.6 {
                    let radius = (x + z) / 4.0;
                    Collider::capsule(radius, y.max(radius * 2.0))
                } else {
                    Collider::Box([x, y, z])
                };
                let from = Mat4::from_rotation_translation(piece.turn, piece.at).inverse();
                let takes = piece.takes.iter();
                let limb = Limb {
                    of: id,
                    bones: takes
                        .map(|&b| (b, (from * bones[b]).to_cols_array()))
                        .collect(),
                };
                let name = match asset.names[piece.bone].as_str() {
                    "" => format!("bone {}", piece.bone),
                    name => name.to_owned(),
                };
                let body = Body {
                    friction: 0.8,
                    ..Body::new(mass * share(piece) / shares)
                };
                let groups = Groups { group: LIMBS, mask };
                let place = (Pos(piece.at.to_array()), Rotation::from_quat(piece.turn));
                let new = self.spawn((Name(name), place.0, place.1, collider, body, groups, limb));
                if let Some(parent) = piece.parent {
                    let hold = Hold::Ball {
                        axis: [0.0, 1.0, 0.0],
                        swing: 50.0,
                        twist: 20.0,
                    };
                    self.join(new, made[parent], piece.joint.to_array(), hold);
                    if let Some(joint) = self.get::<Joint>(new) {
                        // Without it limbs swing like loose doors.
                        let strength = mass * tall * 0.1;
                        self.set(new, Joint { strength, ..joint });
                    }
                }
                made.push(new);
            }
            if !made.is_empty() {
                model.speed = 0.0;
                self.set(id, model);
                self.remove::<Walker>(id);
                self.remove::<Body>(id);
                self.remove::<Solid>(id);
                self.remove::<Sensor>(id);
                self.remove::<Carry>(id);
                self.remove::<Collider>(id);
                #[cfg(feature = "paths")]
                self.remove::<crate::Follow>(id);
            }
            made
        }
    }

    /// Limbs do not outlive their model.
    pub(crate) fn step(w: &mut World) {
        for (id, limb) in w.each::<Limb>() {
            if !w.ids.contains_key(&limb.of) {
                w.despawn(id);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::{Game, Shape};
        use serde_json::json;

        const CLIPS: &[u8] = include_bytes!("../fixtures/clips.glb");

        fn run(g: &mut Game, steps: u32) {
            g.handle(&json!({"op": "step", "n": steps}));
        }

        /// A character of three bones above a floor.
        fn game() -> Game {
            Game::new().setup(|w| {
                w.gravity = [0.0, -9.81, 0.0];
                let floor = Collider::from(Shape::Box([40.0, 1.0, 40.0]));
                w.spawn((Pos([0.0, -0.5, 0.0]), floor, Solid));
                let model = Model {
                    scale: 2.0,
                    offset: [0.0, 0.2, 0.0],
                    ..w.load_model(CLIPS).play("turn")
                };
                let turn = Rotation([10.0, 30.0, 0.0]);
                let shape = Collider::capsule(0.3, 1.8);
                w.spawn((Pos([0.0, 2.0, 0.0]), turn, model, shape, Walker::new(80.0)));
            })
        }

        fn near(a: [[f32; 3]; 2], b: [[f32; 3]; 2]) -> bool {
            let pairs = a.concat().into_iter().zip(b.concat());
            pairs.into_iter().all(|(a, b)| (a - b).abs() < 1.0e-3)
        }

        #[test]
        fn a_limp_model_starts_in_its_pose_falls_whole_and_gets_up() {
            let mut g = game();
            run(&mut g, 10);
            let (floor, hero) = (Id(1), Id(2));
            let before = g.world.bounds(hero).unwrap();
            assert!(g.world.ragdoll(floor, 80.0).is_empty());
            assert!(g.world.ragdoll(hero, f32::NAN).is_empty());
            let limbs = g.world.ragdoll(hero, 80.0);
            assert_eq!(limbs.len(), 3);
            assert_eq!(g.world.ragdoll(hero, 80.0), limbs);
            assert!(near(g.world.bounds(hero).unwrap(), before));
            assert!(!g.world.has::<Walker>(hero) && !g.world.has::<Collider>(hero));
            let bodies = limbs.iter().map(|id| g.world.get::<Body>(*id).unwrap());
            assert!((bodies.map(|b| b.mass).sum::<f32>() - 80.0).abs() < 0.01);

            run(&mut g, 180);
            let [low, high] = g.world.bounds(hero).unwrap();
            assert!(
                low[1] > -0.2 && high[1] < before[1][1] - 0.5,
                "{low:?} {high:?}"
            );
            // Held together: no longer than it was from end to end.
            let long = |[low, high]: [[f32; 3]; 2]| Vec3::from(high).distance(low.into());
            assert!(long([low, high]) < long(before) * 1.3);
            let told = g.handle(&json!({"op": "describe"}))["warnings"].to_string();
            assert!(
                !told.contains("joint") && !told.contains("overlap"),
                "{told}"
            );

            for id in limbs {
                g.world.despawn(id);
            }
            assert!(near(g.world.bounds(hero).unwrap(), before));
        }

        #[test]
        fn limbs_are_drawn_and_go_with_their_model() {
            let mut g = game();
            run(&mut g, 1);
            let drawn = |g: &Game| {
                let mut poses = Default::default();
                let scene = crate::render::Scene::new(&g.world, (64, 64), &mut poses);
                let parts = scene.posed.iter();
                parts
                    .map(|p| p.pose.skeleton.bones.clone())
                    .collect::<Vec<_>>()
            };
            let limbs = g.world.ragdoll(Id(2), 80.0);
            let start = drawn(&g);
            assert!(!start.is_empty());
            run(&mut g, 60);
            assert_ne!(drawn(&g), start);
            g.world.despawn(Id(2));
            run(&mut g, 1);
            assert!(limbs.iter().all(|id| !g.world.ids.contains_key(id)));
        }
    }
}
