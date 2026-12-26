//! Hack old things new: a small renderer with the look of old consoles, for Vulkan 1.0 and browsers.
//!
//! [`gfx`] talks to Vulkan, or to WebGPU or WebGL 2 in browsers, [`mesh`] builds triangles for it on the
//! CPU, [`collide`] keeps things from passing through each other, and [`font`] is the pixel font that
//! [`mesh::Ui`] writes with. See `docs/GUIDE.md` for how a frame is put together.

pub mod collide;
mod cull;
pub mod font;
pub mod gfx;
pub mod mesh;
#[cfg(not(target_arch = "wasm32"))]
mod vulkan;
#[cfg(target_arch = "wasm32")]
mod web;

// Both are part of the public interface, so users need the same versions.
pub use {glam, raw_window_handle};
