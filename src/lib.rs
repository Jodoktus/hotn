//! A small Vulkan 1.0 renderer with a low-resolution retro look, taken from the game Breakpoint.
//!
//! [`gfx`] talks to Vulkan, or to WebGPU or WebGL 2 in browsers, [`mesh`] builds triangles for it on the CPU, and [`font`] is the pixel
//! font that [`mesh::Ui`] writes with. See `README.md` for how a frame is put together.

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
