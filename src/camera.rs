//! Where a picture is taken from.
use glam::{Mat4, Quat, Vec3};

/// Where the picture is taken from. Hand it to [`Frame::look`](crate::gfx::Frame::look).
///
/// ```
/// use hotn::prelude::*;
/// let mut camera = Camera::new(vec3(0.0, 1.7, 5.0), vec3(0.0, 1.0, 0.0));
/// camera.lens = 1.2; // see more at once
/// assert!(camera.right().distance(Vec3::X) < 1e-6);
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// Where it is, in metres. Y points up.
    pub eye: Vec3,
    /// The direction it looks in.
    pub ahead: Vec3,
    /// How far it leans to the side, in radians.
    pub roll: f32,
    /// The angle it sees from top to bottom, in radians. 1.0 is usual.
    pub lens: f32,
}

impl Camera {
    /// Looks from `eye` at `target`.
    pub fn new(eye: Vec3, target: Vec3) -> Camera {
        Camera { eye, ahead: (target - eye).normalize_or(Vec3::NEG_Z), roll: 0.0, lens: 1.0 }
    }

    /// Looks in a direction given by angles, for a camera that a mouse turns. With `yaw` at 0 it looks along
    /// -Z, and more turns it to the right. `pitch` goes from -1.5 (down) to 1.5 (up). Both are in radians.
    pub fn turned(eye: Vec3, yaw: f32, pitch: f32) -> Camera {
        let ahead = Vec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
        Camera { eye, ahead, roll: 0.0, lens: 1.0 }
    }

    /// What is to the right in the picture.
    pub fn right(&self) -> Vec3 {
        let ahead = self.ahead.normalize_or(Vec3::NEG_Z);
        Quat::from_axis_angle(ahead, self.roll) * ahead.cross(Vec3::Y).normalize_or(Vec3::X)
    }

    /// What is up in the picture.
    pub fn up(&self) -> Vec3 {
        self.right().cross(self.ahead.normalize_or(Vec3::NEG_Z))
    }

    /// The matrix for `Globals::view_proj`, for a picture of this width and height. It shows what is between
    /// 6 cm and 500 m away.
    pub fn matrix(&self, size: (f32, f32)) -> Mat4 {
        // Vulkan's Y points down, so the projection has to be flipped.
        Mat4::from_scale(Vec3::new(1.0, -1.0, 1.0))
            * Mat4::perspective_rh(self.lens, size.0.max(1.0) / size.1.max(1.0), 0.06, 500.0)
            * Mat4::look_to_rh(self.eye, self.ahead.normalize_or(Vec3::NEG_Z), self.up())
    }
}
