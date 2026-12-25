//! One object held by another: a sword in a hand, a wheel on a car.

use crate::{Id, Pos, Rotation, World};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Keeps this object at `offset` from another, turned by `turn` from it, after
/// physics in each step. Not for a `Body` or a `Walker`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Attach {
    pub to: Id,
    /// In the owner's own directions.
    pub offset: [f32; 3],
    pub turn: [f32; 3],
}

impl Attach {
    pub fn to(to: Id) -> Self {
        Self {
            to,
            offset: [0.0; 3],
            turn: [0.0; 3],
        }
    }
}

/// The objects from `id` up to the one that holds them all; none in a circle.
fn chain(w: &World, mut id: Id) -> Option<Vec<(Id, Attach)>> {
    let mut seen = BTreeSet::new();
    let mut links = vec![];
    while let Some(link) = w.get::<Attach>(id) {
        if !seen.insert(id) {
            return None;
        }
        links.push((id, link));
        id = link.to;
    }
    Some(links)
}

fn moves_itself(_w: &World, _id: Id) -> bool {
    #[cfg(feature = "physics")]
    return _w.has::<crate::Body>(_id) || _w.has::<crate::Walker>(_id);
    #[cfg(not(feature = "physics"))]
    false
}

pub(crate) fn step(w: &mut World) {
    for (id, _) in w.each::<Attach>() {
        // Owners first, so that a chain arrives in one step.
        for (id, link) in chain(w, id).into_iter().flatten().rev() {
            if moves_itself(w, id) || !w.ids.contains_key(&link.to) {
                continue;
            }
            let Pos(at) = w.get::<Pos>(link.to).unwrap_or_default();
            let owner = w.get::<Rotation>(link.to).unwrap_or_default().quat();
            let at = glam::Vec3::from(at) + owner * glam::Vec3::from(link.offset);
            let turn = owner * Rotation(link.turn).quat();
            if !at.is_finite() || !turn.is_finite() {
                continue;
            }
            w.update(id, Pos(at.to_array()));
            if w.has::<Rotation>(id) || turn != glam::Quat::IDENTITY {
                w.update(id, Rotation::from_quat(turn));
            }
        }
    }
}

pub(crate) fn check(w: &World, out: &mut Vec<Value>) {
    for (id, link) in w.each::<Attach>() {
        if !w.ids.contains_key(&link.to) {
            out.push(json!({"code": "no_owner", "id": id}));
        } else if chain(w, id).is_none() {
            out.push(json!({"code": "attach_cycle", "id": id}));
        } else if moves_itself(w, id) {
            out.push(json!({"code": "attached_physics", "id": id}));
        }
    }
}
