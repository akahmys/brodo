#![doc = include_str!("../README.md")]
//!
//! The design is in the repository's `ARCHITECTURE.md` §5.

pub mod any;
#[doc(hidden)]
pub mod bvh;
pub mod convert;
#[doc(hidden)]
pub mod distance;
pub mod error;
pub mod hermite;
#[doc(hidden)]
pub mod inside;
#[doc(hidden)]
pub mod intersect;
pub mod mesh;
#[cfg(feature = "obj")]
pub mod obj;
mod parity;
pub mod region;
#[cfg(feature = "stl")]
pub mod stl;
#[cfg(feature = "threemf")]
pub mod threemf;
#[doc(hidden)]
pub mod winding;
