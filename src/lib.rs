//! A small Vulkan 1.0 renderer with a low-resolution retro look, taken from the game Breakpoint.
//!
//! [`gfx`] talks to Vulkan, [`mesh`] builds triangles for it on the CPU, and [`font`] is the pixel
//! font that [`mesh::Ui`] writes with. See `README.md` for how a frame is put together.

mod cull;
pub mod font;
pub mod gfx;
pub mod mesh;

// Both are part of the public interface, so users need the same versions.
pub use {glam, raw_window_handle};
