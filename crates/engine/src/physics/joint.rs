//! What holds two objects together: a hinge, a chain, a limb.

use super::{Kind, Physics, pose, vector};
use crate::{Id, Pos, Rotation, World};
use glam::Vec3;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// How fast a motor gets to its speed, for as long as its strength is enough.
const GRIP: f32 = 1.0e4;
/// Ends farther apart than this were not put together, in metres.
const APART: f32 = 0.2;

/// Holds this object to another; at least one of the two is a `Body`. Get one from
/// `World::join`, which finds `at`, `on` and `turn` from where both are. A ring or a
/// bridge ends in a `Solid` with a `Joint` of its own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub to: Id,
    /// The point that is held, from this object and in its own directions.
    pub at: [f32; 3],
    /// The same point, from `to` and in the directions of `to`.
    pub on: [f32; 3],
    /// The `Rotation` of this object seen from `to`, when nothing turned yet.
    pub turn: [f32; 3],
    pub hold: Hold,
    /// What a motor goes for: degrees per second around the axis, or metres per
    /// second along it. Works with `strength`.
    pub speed: f32,
    /// The most that it pushes to keep `speed`, in newton metres, or in newtons in a
    /// `Slide`. With a `speed` of 0 it is a brake or a stiff joint; 0 is loose.
    pub strength: f32,
    /// Whether the two collide with each other.
    pub collide: bool,
}

/// How a `Joint` lets its object move. Every `axis` is in the object's own directions.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Hold {
    /// Not at all: the two are one piece.
    Fixed,
    /// Turns around `axis`: a door, a wheel, an elbow. `limits` in degrees.
    Hinge {
        axis: [f32; 3],
        limits: Option<[f32; 2]>,
    },
    /// Turns every way: a chain, a shoulder. `axis` goes along the limb, `swing` is how
    /// far it leans to any side and `twist` how far it turns around itself, in degrees
    /// each way; 180 is free.
    Ball {
        axis: [f32; 3],
        swing: f32,
        twist: f32,
    },
    /// Goes along `axis` without turning: a drawer, a piston. `limits` in metres.
    Slide {
        axis: [f32; 3],
        limits: Option<[f32; 2]>,
    },
    /// Never farther than this, in metres.
    Rope(f32),
}

impl Joint {
    /// The joint as Rapier has it; none when its numbers are bad.
    fn rapier(&self, id: Id) -> Option<GenericJoint> {
        let numbers = [self.at, self.on, self.turn].concat();
        let good = |v: f32| v.is_finite() && v >= 0.0;
        if !numbers.iter().all(|v| v.is_finite()) || !self.speed.is_finite() || !good(self.strength)
        {
            return None;
        }
        let (locked, axis) = match self.hold {
            Hold::Fixed => (JointAxesMask::LOCKED_FIXED_AXES, [1.0, 0.0, 0.0]),
            Hold::Rope(_) => (JointAxesMask::empty(), [1.0, 0.0, 0.0]),
            Hold::Hinge { axis, .. } => (JointAxesMask::LOCKED_REVOLUTE_AXES, axis),
            Hold::Ball { axis, .. } => (JointAxesMask::LOCKED_SPHERICAL_AXES, axis),
            Hold::Slide { axis, .. } => (JointAxesMask::LOCKED_PRISMATIC_AXES, axis),
        };
        let axis = vector(axis).try_normalize()?;
        // Rapier turns around the X of each side of a joint and slides along it.
        let along = rapier3d::math::Rotation::from_rotation_arc(Vector::X, axis);
        let turn = pose([0.0; 3], self.turn).rotation;
        let mut joint = GenericJoint::new(locked);
        joint.set_local_frame1(Pose::from_parts(vector(self.on), turn * along));
        joint.set_local_frame2(Pose::from_parts(vector(self.at), along));
        joint.set_contacts_enabled(self.collide);
        joint.user_data = id.0.into();
        let range = |[from, to]: [f32; 2]| (from <= to).then_some([from, to]);
        let turns = [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ];
        let (moves, speed): (&[JointAxis], f32) = match self.hold {
            Hold::Fixed => (&[][..], 0.0),
            Hold::Hinge { limits, .. } => {
                if let Some(limits) = limits {
                    joint.set_limits(JointAxis::AngX, range(limits)?.map(f32::to_radians));
                }
                (&turns[..1], self.speed.to_radians())
            }
            Hold::Ball { swing, twist, .. } => {
                for (axis, most) in turns.into_iter().zip([twist, swing, swing]) {
                    let most = Some(most).filter(|v| good(*v))?.to_radians();
                    joint.set_limits(axis, [-most, most]);
                }
                (&turns[..], self.speed.to_radians())
            }
            Hold::Slide { limits, .. } => {
                if let Some(limits) = limits {
                    joint.set_limits(JointAxis::LinX, range(limits)?);
                }
                (&[JointAxis::LinX][..], self.speed)
            }
            Hold::Rope(length) => {
                if length <= 0.0 || !length.is_finite() {
                    return None;
                }
                joint.coupled_axes = JointAxesMask::LIN_AXES;
                joint.set_limits(JointAxis::LinX, [0.0, length]);
                (&[][..], 0.0)
            }
        };
        if self.strength > 0.0 {
            for (i, &axis) in moves.iter().enumerate() {
                // Only the first is the axis; the others of a `Ball` are held still.
                let speed = if i == 0 { speed } else { 0.0 };
                joint.set_motor_velocity(axis, speed, GRIP);
                joint.set_motor_max_force(axis, self.strength);
            }
        }
        Some(joint)
    }
}

/// Makes the joints of Rapier's world match the components, in creation order.
pub(super) fn sync(p: &mut Physics, w: &World) {
    let wanted: BTreeMap<Id, _> = w
        .each::<Joint>()
        .into_iter()
        .filter_map(|(id, joint)| {
            let (one, two) = (p.made.get(&joint.to)?, p.made.get(&id)?);
            if id == joint.to || (one.kind != Kind::Body && two.kind != Kind::Body) {
                return None;
            }
            Some((id, (one.handle, two.handle, joint.rapier(id)?)))
        })
        .collect();
    let joints = &mut p.rapier.impulse_joints;
    p.joints.retain(|id, handle| {
        // Rapier takes the joints of a body away with it.
        let kept = joints.get(*handle).is_some_and(|now| {
            let wanted = wanted.get(id);
            wanted.is_some_and(|&(one, two, _)| (now.body1(), now.body2()) == (one, two))
        });
        if !kept {
            joints.remove(*handle, true);
        }
        kept
    });
    for (id, (one, two, mut joint)) in wanted {
        let Some(&handle) = p.joints.get(&id) else {
            p.joints.insert(id, joints.insert(one, two, joint, true));
            continue;
        };
        let Some(now) = joints.get(handle).map(|now| now.data) else {
            continue;
        };
        // What the solver writes there is not a change of the game.
        joint.enabled = now.enabled;
        for (limit, now) in joint.limits.iter_mut().zip(now.limits) {
            limit.impulse = now.impulse;
        }
        for (motor, now) in joint.motors.iter_mut().zip(now.motors) {
            motor.impulse = now.impulse;
        }
        if joint != now
            && let Some(old) = joints.get_mut(handle, true)
        {
            old.data = joint;
        }
    }
}

/// The joints of a loaded world, by the object that has each.
pub(super) fn known(rapier: &PhysicsWorld) -> BTreeMap<Id, ImpulseJointHandle> {
    let joints = rapier.impulse_joints.iter();
    joints
        .map(|(handle, joint)| (Id(joint.data.user_data as u64), handle))
        .collect()
}

/// The pairs that a joint keeps from colliding, the smaller id first.
pub(super) fn through(w: &World) -> BTreeSet<(Id, Id)> {
    let joints = w.each::<Joint>().into_iter().filter(|(_, j)| !j.collide);
    joints.map(|(id, j)| (id.min(j.to), id.max(j.to))).collect()
}

/// Where an object is and how it is turned.
fn place(w: &World, id: Id) -> Option<(Vec3, glam::Quat)> {
    let Pos(at) = w.get(id)?;
    Some((at.into(), w.get::<Rotation>(id).unwrap_or_default().quat()))
}

pub(super) fn check(w: &World, out: &mut Vec<Value>) {
    for (id, joint) in w.each::<Joint>() {
        let has = |id: Id| super::kind(w, id).is_some();
        let body = |id: Id| w.has::<super::Body>(id);
        let why: String = if !w.ids.contains_key(&joint.to) {
            "`to` does not exist".into()
        } else if id == joint.to {
            "it holds the object to itself".into()
        } else if !has(id) || !has(joint.to) {
            "each of the two needs a `Collider` and `Body`, `Solid` or `Walker`".into()
        } else if !body(id) && !body(joint.to) {
            "one of the two must be a `Body`".into()
        } else if joint.rapier(id).is_none() {
            "a number or an axis does not serve".into()
        } else {
            let (Some((a, turn)), Some((b, other))) = (place(w, id), place(w, joint.to)) else {
                continue;
            };
            let gap = (a + turn * Vec3::from(joint.at)) - (b + other * Vec3::from(joint.on));
            if matches!(joint.hold, Hold::Slide { .. } | Hold::Rope(_)) || gap.length() <= APART {
                continue;
            }
            format!("its two ends are {:.2} m apart", gap.length())
        };
        out.push(json!({"code": "bad_joint", "id": id, "why": why}));
    }
}

impl World {
    /// Gives `id` a `Joint` to `to` at a `point` of the world, as both are now: put them
    /// in place first. To change it later, or to give it a motor, get the `Joint` and
    /// set it back; to let go, remove it. False when one of them has no `Pos`.
    pub fn join(&mut self, id: Id, to: Id, point: [f32; 3], hold: Hold) -> bool {
        let (Some((a, turn)), Some((b, other))) = (place(self, id), place(self, to)) else {
            return false;
        };
        let point = Vec3::from(point);
        let joint = Joint {
            to,
            at: (turn.inverse() * (point - a)).to_array(),
            on: (other.inverse() * (point - b)).to_array(),
            turn: Rotation::from_quat(other.inverse() * turn).0,
            hold,
            speed: 0.0,
            strength: 0.0,
            collide: false,
        };
        self.set(id, joint);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Body, Collider, Game, Shape, Solid};

    fn run(g: &mut Game, steps: u32) {
        g.handle(&json!({"op": "step", "n": steps}));
    }

    fn block(w: &mut World, at: [f32; 3], size: [f32; 3], mass: Option<f32>) -> Id {
        let id = w.spawn((Pos(at), Collider::from(Shape::Box(size))));
        match mass {
            Some(mass) => w.set(id, Body::new(mass)),
            None => w.set(id, Solid),
        };
        id
    }

    fn at(g: &Game, id: Id) -> Vec3 {
        Vec3::from(g.world.get::<Pos>(id).unwrap().0)
    }

    #[test]
    fn a_door_opens_on_its_hinge_up_to_the_limit() {
        let open = |limits| {
            let mut g = Game::new().setup(move |w| {
                let post = block(w, [0.0, 1.0, 0.0], [0.1, 2.0, 0.1], None);
                let door = block(w, [0.5, 1.0, 0.0], [1.0, 2.0, 0.1], Some(10.0));
                let axis = [0.0, 1.0, 0.0];
                assert!(w.join(door, post, [0.0, 1.0, 0.0], Hold::Hinge { axis, limits }));
            });
            run(&mut g, 1);
            assert!(g.world.impulse(Id(2), [0.0, 0.0, 20.0]));
            run(&mut g, 60);
            let door = at(&g, Id(2));
            let edge = door.distance(Vec3::new(0.0, 1.0, 0.0));
            assert!((edge - 0.5).abs() < 0.03, "{door}");
            door
        };
        let stopped = open(Some([-45.0, 0.0]));
        let corner = 0.5 * 45.0_f32.to_radians().sin();
        assert!((stopped.z - corner).abs() < 0.04, "{stopped}");
        assert!((stopped.x - corner).abs() < 0.04, "{stopped}");
        assert!(open(None).distance(stopped) > 0.1);
    }

    #[test]
    fn a_motor_turns_a_wheel_and_a_brake_stops_it() {
        let mut g = Game::new().setup(|w| {
            let car = block(w, [0.0; 3], [1.0; 3], None);
            let wheel = block(w, [0.6, 0.0, 0.0], [0.2, 0.6, 0.6], Some(5.0));
            let hold = Hold::Hinge {
                axis: [1.0, 0.0, 0.0],
                limits: None,
            };
            w.join(wheel, car, [0.6, 0.0, 0.0], hold);
            let joint = w.get::<Joint>(wheel).unwrap();
            w.set(
                wheel,
                Joint {
                    speed: 90.0,
                    strength: 100.0,
                    ..joint
                },
            );
        });
        run(&mut g, 60);
        let up = |g: &Game| g.world.get::<Rotation>(Id(2)).unwrap().quat() * Vec3::Y;
        assert!(up(&g).dot(Vec3::Z) > 0.97, "{}", up(&g));
        let joint = g.world.get::<Joint>(Id(2)).unwrap();
        g.world.set(
            Id(2),
            Joint {
                speed: 0.0,
                ..joint
            },
        );
        run(&mut g, 2);
        let stopped = up(&g);
        run(&mut g, 60);
        assert!(up(&g).dot(stopped) > 0.999, "{} {stopped}", up(&g));
    }

    #[test]
    fn a_limb_leans_no_farther_than_its_swing_and_a_rope_no_farther_than_its_length() {
        let pulled = |hold| {
            let mut g = Game::new().setup(move |w| {
                w.gravity = [9.81, 0.0, 0.0];
                let post = block(w, [0.0; 3], [0.1; 3], None);
                let limb = block(w, [0.0, -0.5, 0.0], [0.1, 1.0, 0.1], Some(2.0));
                w.join(limb, post, [0.0; 3], hold);
            });
            run(&mut g, 240);
            at(&g, Id(2))
        };
        let axis = [0.0, 1.0, 0.0];
        let limb = pulled(Hold::Ball {
            axis,
            swing: 30.0,
            twist: 0.0,
        });
        assert!((limb.x - 0.25).abs() < 0.04, "{limb}");
        assert!((limb.y + 0.433).abs() < 0.04, "{limb}");
        // The end of the limb is held, and its middle is half a metre from it.
        let rope = pulled(Hold::Rope(2.0));
        assert!(rope.x > 1.4 && rope.length() < 2.6, "{rope}");
    }

    #[test]
    fn a_chain_hangs_and_goes_on_the_same_after_a_load() {
        fn chain() -> Game {
            Game::new()
                .saves("test")
                .setup(|w| w.gravity = [0.0, -9.81, 0.0])
                .setup(|w| {
                    let mut last = block(w, [0.0; 3], [0.2; 3], None);
                    for i in 0..6 {
                        let x = 0.25 + 0.5 * i as f32;
                        let link = block(w, [x, 0.0, 0.0], [0.5, 0.1, 0.1], Some(1.0));
                        let hold = Hold::Ball {
                            axis: [1.0, 0.0, 0.0],
                            swing: 180.0,
                            twist: 180.0,
                        };
                        w.join(link, last, [x - 0.25, 0.0, 0.0], hold);
                        last = link;
                    }
                })
        }
        let state = |g: &mut Game| g.handle(&json!({"op": "query"}));
        let mut g = chain();
        run(&mut g, 40);
        g.world.save("a");
        run(&mut g, 91);
        let later = state(&mut g);
        for i in 2..7 {
            let gap = at(&g, Id(i)).distance(at(&g, Id(i + 1)));
            assert!(gap < 0.55, "{i}: {gap}");
        }
        // Six links of half a metre: without joints all would be far below.
        assert!(at(&g, Id(7)).length() < 3.2);

        let mut other = chain();
        other.store = std::mem::take(&mut g.store);
        other.world.load("a");
        run(&mut other, 1);
        assert_eq!(other.world.save_error(), None);
        run(&mut other, 90);
        assert_eq!(state(&mut other), later);

        // Let go, the rest of the chain flies away.
        other.world.remove::<Joint>(Id(4));
        run(&mut other, 60);
        assert!(at(&other, Id(4)).distance(at(&other, Id(3))) > 1.0);
        assert!(at(&other, Id(3)).length() < 1.2);
    }

    #[test]
    fn a_bad_joint_is_told_and_a_good_one_may_overlap() {
        let mut g = Game::new().setup(|w| {
            let post = block(w, [0.0; 3], [1.0; 3], None);
            let arm = block(w, [0.5, 0.0, 0.0], [1.0; 3], Some(1.0));
            w.join(arm, post, [0.0; 3], Hold::Fixed);
        });
        let told = |g: &mut Game| {
            let reply = g.handle(&json!({"op": "describe"}));
            let all = reply["warnings"].as_array().unwrap().clone();
            let codes = ["bad_joint", "overlap"];
            all.into_iter()
                .filter(|w| codes.iter().any(|c| w["code"] == *c))
                .collect::<Vec<_>>()
        };
        assert_eq!(told(&mut g), Vec::<Value>::new());
        let good = g.world.get::<Joint>(Id(2)).unwrap();
        for bad in [
            Joint { to: Id(9), ..good },
            Joint { to: Id(2), ..good },
            Joint {
                hold: Hold::Rope(0.0),
                ..good
            },
            Joint {
                at: [5.0, 0.0, 0.0],
                ..good
            },
        ] {
            g.world.set(Id(2), bad);
            let told = told(&mut g);
            assert!(told.iter().any(|w| w["code"] == "bad_joint"), "{bad:?}");
        }
        assert!(!g.world.join(Id(2), Id(9), [0.0; 3], Hold::Fixed));
    }
}
