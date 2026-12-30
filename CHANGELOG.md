# Changes

## Next

- Faster, with the same results: shapes, text and `World::step` take about half the time, and balls and crowds of bodies
  much less. Water and pictures without a window are faster, too. In Python and JavaScript, calls that take points and
  colours cost less.
- Bodies are no longer squeezed through walls and floors by other bodies. Whoever pushes has to stop.
- Players stay on the ground when they walk down slopes and stairs, so `grounded` stays true and `jump` works there.
- One small, fast body no longer slows the whole world down.
- Balls in a pile sink into each other less and are calmer. That costs some of the time saved above: 1000 balls take
  about half as long as in 0.4.0, 100 balls as long as before.
- `Gfx::picture_with` hands you the pixels without copying them, for videos.
- `cargo run --release --example api` times the calls that fill a frame and move bodies.

## 0.4.0

- `Globals::set_filter` turns the picture into ASCII letters, comic dots, a blueprint and more. `Gfx::add_filter` adds
  filters of your own, written in WGSL. Both are in the Python and JavaScript packages, too.
- `Globals` has a new field, `look`. If you fill in `Globals` without `Default`, set it to zeros.

## 0.3.1

- The JavaScript package is on npm as `@jodoktus/hotn`. Nothing else changed.

## 0.3.0

- hotn for Python, in `python`, and for JavaScript in browsers, in `js`. Both are written in Rust on top of this crate.
- `hotn::liquid` pours water, slime and lava, which flow around the level and carry what is light enough.
- `Frame::sprite` and `Frame::beam` draw smoke and glowing lines without asking for the camera again.
- `hotn::app::key_named` finds a key by its name.
- In browsers, `App::canvas` draws on a canvas of your own, where `Context::quit` works, too. `App::ended` tells you when
  it stops, and why.

## 0.2.0

- `hotn::app` opens a window, or a canvas in browsers, reads keys and mouse, and calls you for every frame. It is behind
  the feature `window`, which is on by default.
- `hotn::prelude` brings in what most programs need.
- `Camera`, `Frame::look`, and `Globals::set_fog`, `set_time` and the screen effects replace filling in fields by hand.
- `Level`, `Gfx::set_level` and `Frame::draw_level` for what stands still.
- `Frame::shapes`, `glow`, `lamp`, `spotlight` and `overlay`; `Builder::block`, `sphere` and `ball`.
- `hotn::texture` and `Gfx::load_textures`. Text now works without loading any textures.
- `Gfx::for_window`, `Gfx::offscreen` and `Gfx::picture`.
- `hotn::collide` keeps players and balls from passing through things.
- Everything is documented, and the tests compile the code in the README and the guide.

To update: there is one more texture layer before yours, `font::HALO`. If you count from `font::COUNT`, nothing changes.
Textures of the wrong size are now an error instead of a panic.

## 0.1.0

The first version.
