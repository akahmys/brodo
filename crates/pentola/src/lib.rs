#![doc = include_str!("../README.md")]
//!
//! The design is in the repository's `ARCHITECTURE.md` §8.

pub mod analysis;
pub mod contour;
pub mod csg;
mod dual;
mod edit;
pub mod error;
pub mod morphology;
mod repair;
pub mod report;
pub mod sdf;
pub mod surface;
mod thin;
