//! The Azure Kinect's depth camera, read and decoded without Microsoft's closed depth engine.
//!
//! A port of OpenK4A's clean-room depth path as dk-link carries it to macOS (MIT; notices in
//! `NOTICE.md` beside this crate): the depth processor's USB command set (`device`), the raw frame
//! and its modes (`frame`), the device's own calibration block (`calblock`), the tables built from
//! it (`model`) and the per-frame decode (`decode`, and as WGSL for a caller's GPU, `gpu`). Blocking
//! and thread-free: the caller owns the thread that reads frames.

mod calblock;
mod decode;
mod device;
mod frame;
pub mod gpu;
mod model;

pub use decode::Decoder;
pub use device::{ColourCameraAt, Error, Kinect};
pub use frame::Mode;
pub use model::ColourCamera;
