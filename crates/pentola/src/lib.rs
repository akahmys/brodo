#![doc = include_str!("../README.md")]
//!
//! The design is in the repository's `ARCHITECTURE.md` §8.

pub mod analysis;
mod combine;
pub mod contour;
mod coords;
mod crossings;
pub mod csg;
mod dual;
mod edit;
pub mod error;
pub mod mass;
pub mod morphology;
pub mod nearest;
pub mod offset;
mod rebuild;
mod repair;
pub mod report;
pub mod sdf;
pub mod solid;
pub mod surface;
mod thin;
pub mod voids;
