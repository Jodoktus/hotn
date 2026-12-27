# Changes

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
- `hotn::liquid` pours water, slime and lava, which flow around the level and carry what is light enough.
- Everything is documented, and the tests compile the code in the README and the guide.

To update: there is one more texture layer before yours, `font::HALO`. If you count from `font::COUNT`, nothing changes.
Textures of the wrong size are now an error instead of a panic.

## 0.1.0

The first version.
