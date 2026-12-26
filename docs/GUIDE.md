# Guide

How to feed hotn, in detail. For a first look, see the [README](../README.md); for a complete program,
[`examples/cube.rs`](../examples/cube.rs).

- [Setting up](#setting-up)
- [Conventions](#conventions)
- [Shadows and reflections](#shadows-and-reflections)
- [Lights](#lights)
- [Speed](#speed)
- [`Globals`](#globals)
- [Infection and ruin](#infection-and-ruin)
- [Collision](#collision)
- [In a browser](#in-a-browser)
- [Source files](#source-files)

## Setting up

```rust
let mut gfx = hotn::gfx::Gfx::new(Some(&window), (1280, 720), true, false)?; // size, vsync, validate
let mut layers = hotn::font::textures(); // white and the font, which `Ui` needs first
layers.extend(my_textures);              // yours start at layer `font::COUNT`
gfx.set_textures(&layers)?;
```

The window has to outlive the `Gfx`. Without a window (`None::<&winit::window::Window>`),
`draw(&mut frame, true)` returns the picture as RGBA8. With `validate`, Vulkan's validation layer checks every call,
if it is installed.

## Conventions

- Right-handed, Y up. Triangles are counter-clockwise from the front.
- Vulkan's Y points down, so flip the projection: `Mat4::from_scale(vec3(1.0, -1.0, 1.0)) * Mat4::perspective_rh(..)`.
- Textures are 128x128 RGBA8 sRGB, row 0 at the top, with nearest sampling, repeating.
- Vertex colours are linear multipliers on the texel and may go above 1. The renderer clamps at 4.
- Interface positions are pixels of the small picture. `Gfx::small_size` gives its size.
- A frame holds up to 400,000 vertices besides the level mesh. What does not fit is left out, the interface last.

### Vertex lists of a `Frame`

| List | Drawn as |
|---|---|
| `level` | Parts (first index, count) of the mesh given to `Gfx::set_static` |
| `level_unseen` | More parts of it, drawn only for shadows and the mirror |
| `solid`, `gun` | Opaque. Texels with alpha under 0.5 are cut out |
| `add`, `gun_add` | Added to the picture |
| `blend` | Alpha blended |
| `ui` | Interface, in front of everything |

The gun lists are for things held close to the camera. They get their own slice of depth, so they never
poke into walls. Their vertices need the `GUN` flag to use `gun_proj`.

### Flags

`Vertex::tex` is a texture layer plus any of these flags:

| Flag | Meaning |
|---|---|
| `GUN` | Uses `gun_proj` instead of `view_proj` |
| `UI` | Position is in pixels. `Ui` sets it for you |
| `GLOW` | Texture alpha is glow, not transparency |
| `EMISSIVE` | Ignores lights, and shows further through fog |
| `WORLD` | The infection (see below) can overwrite it |
| `SOFT` | Alpha is blended. Use it in `add` and `blend` |
| `SKY` | No fog, and casts no shadow |
| `MIRROR` | Reflects, where it lies on the mirror plane |

## Shadows and reflections

Both are off until you ask for them, every frame, after `Frame::clear`:

```rust
// Direction towards the sun, centre and radius of the area with shadows, darkness from 0 to 1.
frame.globals.set_sun(vec3(0.5, 0.8, 0.35), player, 20.0, 0.7);
// A point on the mirror, the side it reflects on, strength from 0 to 1.
frame.globals.set_mirror(vec3(0.0, 0.0, 0.0), Vec3::Y, 0.6);
// Optional, for wet ground: how much is under water, and how far the picture in it trembles, in pixels.
frame.globals.set_puddles(0.5, 1.0);
```

- The sun only takes light away. The light itself is in the vertex colours, so give `set_sun` the direction
  that they were made with.
- `level` and `solid` cast shadows. Everything receives them except `EMISSIVE`, `GUN`, `SKY` and `UI` vertices.
  The lights in `light_pos` cast none.
- Set `cam` too, or the mirror stays off. There is one mirror plane. Vertices need the `MIRROR` flag to reflect,
  and only where they lie on the plane, so a floor's sides stay plain.
- The gun and the interface do not show in the mirror.
- If you leave parts of the level out because the camera does not see them, list them in `level_unseen`, or
  their shadows and reflections go missing.
- The mirror draws the scene a second time, and the sun draws `level` and `solid` once more. Both keep to what
  can be seen: without a mirror in view, the mirror costs next to nothing.

## Lights

Like the sun, these have to be set every frame, after `Frame::clear`:

```rust
let g = &mut frame.globals;
g.add_light(lamp, 4.0, vec3(2.0, 0.7, 0.2));                // position, radius, colour
g.add_spot(from, direction, 9.0, 0.3, vec3(0.2, 0.9, 2.2)); // the angle is from the middle to the edge
g.set_shading(0.9, 0.8, 40.0);                              // facing, highlights, their sharpness
g.set_bloom(0.9, 0.55);                                     // strength, how bright a pixel has to be
// The beam in the air. A `sprite` at `from` makes a good lamp for it.
cone(&mut frame.add, eye, from, direction, 5.5, 0.3, WHITE | SOFT | EMISSIVE, vec4(0.1, 0.3, 0.8, 1.0));
```

- There is room for 24 lights of both kinds together. `add_light` and `add_spot` return false when it is full.
- Without `set_shading`, a light reaches all sides of a thing alike. It is flat shading, with one normal per
  triangle, and leaves out the `GUN`, `SOFT` and `EMISSIVE` vertices.
- Lights shine through walls. Only the sun casts shadows.
- The interface does not glow, and no glow falls on it.

## Speed

- The level mesh is tested in chunks of 64 triangles, in the order of its indices, and only chunks in view are
  drawn. You can put the whole level in `Frame::level`. Keep triangles that are near each other together in the
  index list, or the chunks get too big to leave out.
- While the level wobbles (`virus[1]`), all of it is drawn.
- The other lists are drawn as they are, so leave out what is far out of view yourself.
- Every light is worked out for every pixel, so add only those near the camera. Bloom has a small fixed cost.
- Textures without transparent texels make shadows cheaper.
- A smaller radius in `set_sun` draws less.

## `Globals`

| Field | Values |
|---|---|
| `view_proj`, `gun_proj` | Camera matrices |
| `cam` | Camera x, y, z, then time in seconds |
| `fog` | Colour, also used as the background |
| `params` | Fog start and end. `draw` fills in the rest |
| `virus` | Level of ruin, wobble, texture warp, **number of lights** |
| `spread` | Number of circles, their soft edge, settled snow (0 to 1) |
| `circles` | Infected areas: x, z, radius |
| `refuge` | An area the infection stays out of: x, z, radius, strength |
| `light_pos`, `light_col`, `light_dir` | Up to 24 lights. `add_light` and `add_spot` fill them in |
| `gloss`, `bloom` | Set by `set_shading` and `set_bloom` |
| `sun`, `sun_proj`, `mirror`, `shine` | Set by `set_sun` and `set_mirror` |
| `mirror_proj` | `draw` fills it in |
| `post[0]` | Colour split, scanlines, tearing, block size |
| `post[1]` | Noise, roll, red edges, fade to black |
| `post[2]` | Tint colour and amount |
| `post[3]` | Only the second value is yours: brightness |

## Infection and ruin

![A hall where a green and black chessboard replaces parts of the walls](images/infection.png)

`virus`, `spread`, `circles` and `refuge` drive the "infection", which turns parts of the world into a chessboard.
It comes from the game Breakpoint, where hotn began, and so do the names. All of it is off by default.

A `LevelVertex` has a life: it is drawn from one level of ruin up to another, so one mesh can hold a place
both whole and ruined. For a plain mesh, use a life of `[0.0, 9.0]` and a `turn` of `9.0`.

## Collision

`hotn::collide` keeps things from passing through each other. It takes the triangles you draw anyway, so nothing has to
be marked as solid:

```rust
let mut world = World::new(&vertices, &indices);   // the same lists as for set_static
world.bodies.push(Body::player(vec3(0.0, 0.0, 5.0))); // where the feet are
world.bodies.push(Body::ball(vec3(0.0, 4.0, 0.0), 0.3));

// Every frame:
let me = &mut world.bodies[0];
(me.speed.x, me.speed.z) = (walk.x, walk.z);
if jump && me.grounded {
    me.speed.y = 4.8;
}
world.set_moving(&frame.solid); // cars, doors, lifts: before the bodies themselves are added to the list
world.step(seconds);
```

- A `Body` is a ball or an upright capsule. Players climb steps up to `climb`, stand still on gentle slopes and slide
  along walls. Balls roll, bounce, and turn by themselves: draw them with `turn`.
- Fast bodies move in small steps, so they do not jump through thin walls. A *moving* thing that travels more than a
  body's radius in one frame can still end up around it.
- Everything in the level mesh is solid, also parts that have fallen to ruin. Leave out of the lists for `World` what
  people should walk through.
- What moves pushes bodies out of its way, but does not carry along whoever stands on it, except up and down.
- `is_free` tells whether there is room for a body, for one before you put something new there.
- Boxes do not tumble. Everything that moves freely is round.

## In a browser

Build for `wasm32-unknown-unknown`, and the same crate draws on a canvas, with WebGPU, or with WebGL 2 where that is
missing. Only the start differs:

```rust
let mut gfx = hotn::gfx::Gfx::for_canvas(canvas, (width, height)).await?; // a web_sys::HtmlCanvasElement
```

- `draw` cannot return the picture, and `set_vsync` changes nothing.
- `set_stretched(true)` lets the browser do most of the scaling, which is much faster without a graphics card. The canvas
  then needs a size in CSS and `image-rendering: pixelated`.
- With winit, use `ControlFlow::Wait` and `request_redraw` after each frame. `Poll` makes Firefox several times slower.
- The shaders are the same files. `build.rs` lists the few lines that differ, and stops if it cannot find one of them.
- `examples/web/build.sh` makes one page out of `examples/fly.rs` that needs no server or other files. It asks for
  `wasm-bindgen-cli` if that is missing. Add `#snow` or another scene's name to the address to start there.

## Source files

| File | What it does |
|---|---|
| `src/gfx.rs` | `Frame`, `Globals`, `Vertex`, `LevelVertex`, and what the two below share |
| `src/vulkan.rs` | `Gfx` on Vulkan: device, swapchain, textures, the passes |
| `src/web.rs` | `Gfx` in browsers, on WebGPU or WebGL 2 |
| `src/cull.rs` | Finds the parts of the level that a picture can show |
| `src/mesh.rs` | Builds triangles: `Builder` (boxes, turned shapes), `sprite`, `beam`, `cone`, and `Ui` (rectangles, text) |
| `src/collide.rs` | Keeps players and balls from passing through things |
| `src/font.rs` | 5x7 pixel font: A-Z, 0-9, punctuation and Polish letters, drawn as capitals |
| `shaders/scene.wgsl` | Everything in the scene and the interface |
| `shaders/post.wgsl` | Scaling, dithering and screen effects |
