#[cfg(test)]
use rapier3d::parry as backend;

#[cfg(test)]
#[path = "../../queries.rs"]
mod queries;

#[cfg(test)]
#[path = "../../terrain.rs"]
mod terrain;

#[cfg(test)]
mod controller;
