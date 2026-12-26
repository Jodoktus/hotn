//! Makes texture layers for [`Gfx::load_textures`](crate::gfx::Gfx::load_textures). Each is [`TEX_SIZE`] by [`TEX_SIZE`] texels of RGBA8.
//!
//! ```
//! use hotn::{texture, gfx::TEX_SIZE};
//! let tiles = texture::checker([230, 230, 230], [90, 90, 100], 4);
//! // Your own, texel by texel: here a round hole in a white sheet.
//! let ring = texture::paint(|x, y| {
//!     let (x, y) = (x as f32 - 63.5, y as f32 - 63.5);
//!     [255, 255, 255, if x.hypot(y) < 40.0 { 0 } else { 255 }]
//! });
//! assert_eq!(tiles.len(), TEX_SIZE * TEX_SIZE * 4);
//! assert_eq!(ring.len(), tiles.len());
//! ```
use crate::gfx::TEX_SIZE;

/// Asks `color` for the RGBA of each texel. `x` goes right and `y` goes down.
pub fn paint(color: impl Fn(usize, usize) -> [u8; 4]) -> Vec<u8> {
    (0..TEX_SIZE * TEX_SIZE).flat_map(|i| color(i % TEX_SIZE, i / TEX_SIZE)).collect()
}

/// One colour all over, as red, green and blue.
///
/// Lamps light the texture and do not know the `tint` of a shape. So under a strong lamp, a white texture with a red
/// tint turns white, and this stays red.
pub fn plain([r, g, b]: [u8; 3]) -> Vec<u8> {
    paint(|_, _| [r, g, b, 255])
}

/// A chessboard in two colours. `squares` is how many there are next to each other, best 2, 4, 8 or 16.
pub fn checker(a: [u8; 3], b: [u8; 3], squares: usize) -> Vec<u8> {
    let size = (TEX_SIZE / squares.max(1)).max(1);
    paint(|x, y| {
        let [r, g, b] = if (x / size + y / size) % 2 == 0 { a } else { b };
        [r, g, b, 255]
    })
}

/// Takes a picture of any size and scales it without smoothing. `pixels` is RGBA8, row by row from the top, which
/// is what image crates give you.
///
/// # Panics
///
/// If `pixels` is not `width * height * 4` bytes long, or empty.
pub fn from_rgba(width: usize, height: usize, pixels: &[u8]) -> Vec<u8> {
    assert!(width > 0 && height > 0, "the picture is empty");
    assert_eq!(pixels.len(), width * height * 4, "{width} x {height} RGBA8 pixels need {} bytes", width * height * 4);
    paint(|x, y| {
        let i = (y * height / TEX_SIZE * width + x * width / TEX_SIZE) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_a_picture() {
        let small = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [9, 9, 9, 0]].concat();
        let t = from_rgba(2, 2, &small);
        let at = |x: usize, y: usize| &t[(y * TEX_SIZE + x) * 4..][..4];
        assert_eq!(at(0, 0), [255, 0, 0, 255]);
        assert_eq!(at(127, 63), [0, 255, 0, 255]);
        assert_eq!(at(63, 64), [0, 0, 255, 255]);
        assert_eq!(at(64, 127), [9, 9, 9, 0]);
    }

    #[test]
    fn checks_alternate() {
        let t = checker([1; 3], [2; 3], 4);
        assert_eq!((t[0], t[32 * 4], t[32 * TEX_SIZE * 4], t[(32 * TEX_SIZE + 32) * 4]), (1, 2, 2, 1));
    }
}
