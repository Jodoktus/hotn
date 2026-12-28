//! Hack old things new: a small 3D renderer with the look of old consoles, for Vulkan 1.0 and browsers.
//!
//! A turning box on a tiled floor, under a lamp:
//!
//! ```no_run
#![doc = include_str!("../examples/hello.rs")]
//! ```
//!
//! # Where to find what
//!
//! | You want to | Look at |
//! |---|---|
//! | Open a window, read keys and the mouse | [`app`] |
//! | Place the camera | [`Camera`](camera::Camera), [`Frame::look`](gfx::Frame::look) |
//! | Draw things that move | [`Frame::shapes`](gfx::Frame::shapes), [`Builder`](mesh::Builder) |
//! | Draw things that stand still | [`Level`](mesh::Level), [`Gfx::set_level`](gfx::Gfx::set_level) |
//! | Put up lamps and spotlights | [`Frame::lamp`](gfx::Frame::lamp), [`Frame::spotlight`](gfx::Frame::spotlight) |
//! | Have shadows, mirrors, fog, bloom, scanlines | [`Globals`](gfx::Globals) |
//! | Turn the picture into letters, comic dots, or something of your own | [`filter`] |
//! | Write text | [`Frame::overlay`](gfx::Frame::overlay), [`Ui`](mesh::Ui) |
//! | Use your own pictures as textures | [`texture`], [`Gfx::load_textures`](gfx::Gfx::load_textures) |
//! | Keep things from passing through each other | [`collide`] |
//! | Pour water, slime and lava | [`liquid`] |
//! | Play sounds and music | [`sound`] |
//! | Draw into a file, without a window | [`Gfx::offscreen`](gfx::Gfx) |
//!
//! `use hotn::prelude::*;` brings all of it in at once. The
//! [guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md) explains how it fits together.
//!
//! # Features
//!
//! `window` is on by default and adds [`app`], which uses winit. Turn it off with `default-features = false` to bring
//! your own window: anything that has a `raw_window_handle` works.
//!
//! `sound` is on by default, too, and lets [`sound::Mixer`] use the speakers. Without it, it only mixes into memory.
#![warn(missing_docs)]

#[cfg(feature = "window")]
pub mod app;
pub mod camera;
pub mod collide;
mod cull;
pub mod filter;
pub mod font;
pub mod gfx;
pub mod liquid;
pub mod mesh;
mod mixer;
pub mod sound;
#[cfg(feature = "sound")]
mod speaker;
pub mod texture;
#[cfg(not(target_arch = "wasm32"))]
mod vulkan;
#[cfg(target_arch = "wasm32")]
mod web;

// Both are part of the public interface, so users need the same versions.
pub use {glam, raw_window_handle};

/// Everything most programs need, for `use hotn::prelude::*;`.
pub mod prelude {
    #[cfg(feature = "window")]
    pub use crate::app::{App, Context, Input, Key};
    pub use crate::camera::Camera;
    pub use crate::collide::{Body, World};
    pub use crate::filter::Filter;
    pub use crate::font::{HALO, WHITE};
    pub use crate::gfx::{Frame, Gfx, EMISSIVE, MIRROR, SKY, SOFT};
    pub use crate::liquid::Liquid;
    pub use crate::mesh::{Builder, Level, Light, Ui};
    pub use crate::sound::{Mixer, Play, Sound, Synth, Tune, Voice, Wave};
    pub use crate::texture;
    pub use glam::{vec2, vec3, vec4, Mat4, Quat, Vec2, Vec3, Vec4};
}

/// Compiles the code in the README and the guide.
#[cfg(all(doctest, feature = "window"))]
mod pages {
    #[doc = include_str!("../README.md")]
    struct Readme;
    #[doc = include_str!("../docs/GUIDE.md")]
    struct Guide;
}
