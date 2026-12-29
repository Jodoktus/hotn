# Changes

## Unreleased

- `Model` loads STL files, and `Builder::model` draws them. It joins and merges triangles until there are only as many as
  the shape needs, and `simplify` goes as low as you like. It is in the Python and JavaScript packages, too.
- `Input::dropped` lists files that were dropped onto the window.
- `Level::build` and `Level::from_triangles` keep corners that are the same only once, which leaves less to work out for
  the graphics card. `Level::vertices` is shorter for that reason. Use `indices` to find the corners of a triangle.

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
