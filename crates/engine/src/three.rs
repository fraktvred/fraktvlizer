//! Drawing 3D sources (`Show::objects`). Each 3D clip of a frame is a mesh pass before the frame's
//! other passes (like a simulation's steps), with depth and 4× MSAA, into a texture of its own
//! cleared to transparent; its source step (`Step::Object`) then samples that texture like any
//! source and writes it un-premultiplied (`OBJECT_FRAGMENT`), since the engine is straight alpha and
//! a resolved edge is premultiplied. So effects, the layer's blend, transitions and pictures need
//! nothing of their own; a layer lowered over budget draws its mesh in a smaller corner (`Draw::drawn`).
//!
//! The camera is fixed in front (user, 2026-11-19): the audience never sees an orbit.

use super::*;
use crate::mesh::{self, DOT_FLOATS, LINE_FLOATS, MOST_DOTS, MOST_SAMPLES, MOST_SPREAD, VERTEX_FLOATS};
use crate::model::MOST_NODES;
use crate::presets::{PresetKind, preset};

mod chain;
mod draw;
mod rows;
mod shaders;
mod shared;
mod stage;
#[cfg(test)]
mod tests;

use chain::*;
use rows::*;
use shaders::*;
use shared::*;
use stage::*;

pub(crate) use draw::mesh_pipeline;
pub use rows::not_drawn;
pub(crate) use shared::Meshes;
pub(crate) use stage::Stage;

/// Beads' radius in the unit ball, by Size: small balls to marbles.
fn bead_radius(size: f32) -> f32 {
    0.012 + size.clamp(0.0, 1.0) * 0.06
}

/// Beads' distance from one to the next in the unit ball, by Spacing: at 0.15 (its default) as far as
/// a bead at Size 0.3 is wide, which is how far apart they sat before Spacing (Size set both). So a
/// Beads saved with four values gets Spacing = Size / 2 (`mend_objects`) and looks as it did.
pub(crate) fn bead_spacing(spacing: f32) -> f32 {
    0.012 + spacing.clamp(0.0, 1.0) * 0.12
}

/// Voxels' cell in the unit ball, by Size: a fine scan at 0, a few big blocks across the object at 1.
/// Moved down (user, 2026-11-20: smallest and biggest both too big) from 0.03..0.67, then the smallest
/// halved (user, 2026-12-04); much below 0.011 the mesh's `MOST_SAMPLES` dots no longer fill every cell
/// of a sphere and the scan shows holes.
fn voxel_size(size: f32) -> f32 {
    0.011 + size.clamp(0.0, 1.0).powf(0.84) * 0.441
}

/// Floats of a mesh pass's values (`MESH_UNIFORM`): the camera, the placement, the frame, the
/// look, the surface's and the light's values, and `MOST_ROWS` rows of children.
pub(crate) const MESH_FLOATS: usize = 16 + 16 + 4 + 4 + 4 + 4 + 4 + MOST_ROWS * Row::FLOATS + MOST_NODES * 16 + SPECTRUM_BINS;

/// Children a mesh pass runs; the rest are left out.
pub(crate) const MOST_ROWS: usize = 16;

/// Copies one object may draw, all cloners multiplied. shortcut: past it the last cloners count 1;
/// raise it if a show wants more and the GPU keeps up.
const MOST_COPIES: u32 = 4096;

/// Mesh passes in one submission. shortcut: a frame with more 3D clips draws the rest not at all;
/// grow the buffer as `stage_uniforms` does if a show ever needs it.
const MOST_DRAWS: usize = 64;

/// Beads or cubes one object draws, all its copies together: as many as before Voxels' cells got
/// smaller (`MOST_DOTS` under a Ring of 16), about 10 ms at 4K on an M3 Pro.
const MOST_PIECES: u32 = 327_680;

/// Dots whose quads are at least this many pixels from middle to side (Particles' Size and Glow, Points'
/// Size, on the rows drawn) draw single-sampled with no depth, straight into the picture (`Key::BigDots`):
/// they are added up with no depth test and fade out before their quads' edges, so the 4x samples were
/// four times the blending for the same picture (2026-11-20, RTX 3080 at 4K: Particles at full Count and
/// Glow 3.5 to 1.25 ms GPU, under a Ring of 16 9.9 to 5.5; at 1080p within 2 of 255, Points' harder edge
/// 16 on a few edge pixels). Smaller dots keep the samples: single-sampled, a dot under a pixel either
/// covers its middle whole or is gone, so they came out harder and would twinkle (pictures, 1080p).
pub(crate) const BIG_DOT: f32 = 3.0;

/// MSAA samples of the mesh pass: WebGPU guarantees 4 for `WORK_FORMAT` and `Depth32Float`.
const SAMPLES: u32 = 4;

const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The camera: vertical field of view, and how far it stands from the origin along +z.
const FIELD: f32 = 30.0 * std::f32::consts::PI / 180.0;
const DISTANCE: f32 = 4.0;

/// Where each part of a mesh pass's values starts (`struct M` in `MESH_UNIFORM`): the camera's and
/// the placement's matrices, then `frame`, `look`, `surface`, `light`, `more`, the rows.
const CLIP_AT: usize = 0;
const MODEL_AT: usize = 16;
const FRAME_AT: usize = 32;
const LOOK_AT: usize = 36;
const SURFACE_AT: usize = 40;
const LIGHT_AT: usize = 44;
const MORE_AT: usize = 48;
const ROWS_AT: usize = 52;

/// A vec4 slot's components (`.x` to `.w`): a surface's or light's values sit in them by position
/// (`four`), and what `object_step` works out on the CPU replaces one (`MESH_UNIFORM` says which).
const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;
const W: usize = 3;

/// Where the node slots' matrices start.
const NODES_AT: usize = ROWS_AT + MOST_ROWS * Row::FLOATS;

/// Where the spectrum starts (`Signals::spectrum` as the 2D passes get it in `u.spec`), read by `spectrum(x)`.
const SPEC_AT: usize = NODES_AT + MOST_NODES * 16;
