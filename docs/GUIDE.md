# Guide

How to feed hotn, in detail. For a first look, see the [README](../README.md); for a complete program,
[`examples/cube.rs`](../examples/cube.rs). The code here is Rust. [Python](../python/README.md#coming-from-the-guide) and
[JavaScript](../js/README.md#coming-from-the-guide) use the same names, and their pages list what differs.

- [Your first program](#your-first-program)
- [Drawing](#drawing)
- [Without the app](#without-the-app)
- [Conventions](#conventions)
- [Shadows and reflections](#shadows-and-reflections)
- [Lights](#lights)
- [Screen effects](#screen-effects)
- [Speed](#speed)
- [`Globals`](#globals)
- [Infection and ruin](#infection-and-ruin)
- [Collision](#collision)
- [Liquids](#liquids)
- [Sound](#sound)
- [In a browser](#in-a-browser)
- [Source files](#source-files)

## Your first program

`hotn::app` opens the window and calls you for every frame:

```rust,no_run
use hotn::prelude::*;

struct Game {
    tiles: u32,
    x: f32,
}

// Once: load what you need. What you return comes back in every frame.
fn start(gfx: &mut Gfx) -> Result<Game, String> {
    let tiles = gfx.load_textures(&[texture::checker([210; 3], [90; 3], 8)])?;
    gfx.set_level(&Level::build(Light::night(), |b| {
        b.block(vec3(0.0, -0.1, 0.0), vec3(20.0, 0.2, 20.0), tiles, Vec3::ONE);
    }))?;
    Ok(Game { tiles, x: 0.0 })
}

// For every frame: move things, then draw them.
fn draw(game: &mut Game, cx: &mut Context) {
    game.x += cx.input.wasd().x * 3.0 * cx.seconds;
    cx.look(&Camera::new(vec3(0.0, 3.0, 6.0), Vec3::ZERO));
    cx.frame.draw_level();
    cx.frame.lamp(vec3(0.0, 3.0, 2.0), 9.0, vec3(2.0, 1.2, 0.5));
    cx.frame.shapes(Light::night()).block(vec3(game.x, 0.5, 0.0), Vec3::ONE, game.tiles, Vec3::ONE);
    cx.ui().label(8.0, 8.0, 1.0, [1.0; 4], &format!("x {:.1}", game.x));
}

fn main() -> Result<(), String> {
    hotn::app::run("My game", start, draw)
}
```

`cx.input` knows keys, mouse, wheel and the first finger on a touch screen. `App::new(title)` has more options, such as
the size of the window. [`examples/game.rs`](../examples/game.rs) goes on from here, with walking, jumping and throwing.

## Drawing

| For | Use |
|---|---|
| Things that stand still | `Level::build`, `gfx.set_level` once, then `frame.draw_level()` |
| Things that move | `frame.shapes(light)`: `block`, `cube`, `sphere`, `taper`, `turned`, `face` |
| Glows, lamps, beams | `frame.glow`, `frame.lamp`, `frame.spotlight` |
| Smoke and sprites | `hotn::mesh::sprite` into `frame.blend` or `frame.add` |
| Text and boxes on top | `cx.ui()`, or `frame.overlay(size)` |
| A model of your own | Push `Vertex` values into `frame.solid`, or `Level::from_triangles` |

Call `look` before glows and beams, because they turn to the camera.

A `tex` is the number of a texture layer. `WHITE` is plain, `HALO` is a soft round glow, and yours start at what
`gfx.load_textures` returns. Make them with `hotn::texture`: `plain`, `checker`, `paint` for each texel, or `from_rgba` for a picture
that you loaded with an image crate.

Lamps light the texture, and do not know the `tint` of a shape. A white texture with a red tint turns white under a strong
lamp. Where lamps shine, put the colour in the texture, with `texture::plain`.

## Without the app

Bring any window that has a `raw_window_handle`, as [`examples/cube.rs`](../examples/cube.rs) does:

```rust,no_run
use hotn::prelude::*;

fn open(window: &winit::window::Window) -> Result<Gfx, String> {
    let size = window.inner_size();
    Gfx::for_window(window, (size.width, size.height))
}
```

The window has to outlive the `Gfx`. Then, for every frame, call `frame.clear()`, fill it, and `gfx.draw(&mut frame, false)`.
Tell it about new sizes with `gfx.resize`.

Or draw without a window:

```rust,no_run
use hotn::prelude::*;

fn picture() -> Result<Vec<u8>, String> {
    let mut gfx = Gfx::offscreen((1920, 1080))?;
    let mut frame = Frame::default();
    frame.look(&Camera::new(vec3(2.0, 2.0, 4.0), Vec3::ZERO), gfx.small_size());
    frame.shapes(Light::day()).block(Vec3::ZERO, Vec3::ONE, WHITE, Vec3::ONE);
    gfx.picture(&mut frame) // RGBA8, row by row from the top
}
```

`Gfx::new` has all options. With its `validate`, Vulkan's validation layer checks every call, if it is installed.

## Conventions

- Right-handed, Y up. Triangles are counter-clockwise from the front.
- `Camera` makes the matrices. If you make your own, flip the projection, because Vulkan's Y points down:
  `Mat4::from_scale(vec3(1.0, -1.0, 1.0)) * Mat4::perspective_rh(..)`.
- Textures are 128x128 RGBA8 sRGB, row 0 at the top, with nearest sampling, repeating.
- Vertex colours are linear multipliers on the texel and may go above 1. The renderer clamps at 4.
- The picture is drawn small, 200 to 400 pixels high depending on the window, and then enlarged. `App::lines` or
  `Gfx::set_lines` asks for more pixels, 270 being normal. `Gfx::small_size` gives its size.
- Interface positions are pixels of the interface, which is 200 to 400 pixels high, too, and stays like that in a finer
  picture. So count from `cx.size()` for things at the bottom or on the right. Without `hotn::app`, that is `Gfx::ui_size`.
- A frame holds up to 400,000 vertices besides the level mesh. What does not fit is left out, the interface last.

### Vertex lists of a `Frame`

| List | Drawn as |
|---|---|
| `level` | Parts (first index, count) of the mesh given to `Gfx::set_level`. `draw_level` lists all of it |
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
use hotn::prelude::*;

fn sun_and_mirror(frame: &mut Frame, player: Vec3) {
    // Direction towards the sun, centre and radius of the area with shadows, darkness from 0 to 1.
    frame.globals.set_sun(Light::day().dir, player, 20.0, 0.7);
    // A point on the mirror, the side it reflects on, strength from 0 to 1.
    frame.globals.set_mirror(vec3(0.0, 0.0, 0.0), Vec3::Y, 0.6);
    // Optional, for wet ground: how much is under water, and how far the picture in it trembles, in pixels.
    frame.globals.set_puddles(0.5, 1.0);
    // Only what has this flag reflects.
    frame.shapes(Light::day()).block(vec3(0.0, -0.1, 0.0), vec3(9.0, 0.2, 9.0), WHITE | MIRROR, Vec3::ONE);
}
```

- The sun only takes light away. The light itself is in the vertex colours, so give `set_sun` the direction
  that they were made with.
- `level` and `solid` cast shadows. Everything receives them except `EMISSIVE`, `GUN`, `SKY` and `UI` vertices.
  The lights in `light_pos` cast none.
- Without `look`, set `cam` yourself, or the mirror stays off. There is one mirror plane. Vertices need the `MIRROR` flag to reflect,
  and only where they lie on the plane, so a floor's sides stay plain.
- The gun and the interface do not show in the mirror.
- If you leave parts of the level out because the camera does not see them, list them in `level_unseen`, or
  their shadows and reflections go missing.
- The mirror draws the scene a second time, and the sun draws `level` and `solid` once more. Both keep to what
  can be seen: without a mirror in view, the mirror costs next to nothing.

## Lights

Like the sun, these have to be set every frame, after `Frame::clear`:

```rust
use hotn::prelude::*;

fn lights(frame: &mut Frame) {
    // With a glow or a beam that you can see. Place, radius, colour:
    frame.lamp(vec3(0.0, 2.0, 0.0), 4.0, vec3(2.0, 0.7, 0.2));
    // From, to, the angle from the middle to the edge, colour:
    frame.spotlight(vec3(-3.0, 4.0, 0.0), Vec3::ZERO, 0.3, vec3(0.2, 0.9, 2.2));
    // Only the light:
    frame.globals.add_light(vec3(5.0, 2.0, 0.0), 6.0, vec3(0.5, 0.5, 2.0));
    // How much it matters which way things face, highlights, and how small those are.
    frame.globals.set_shading(0.9, 0.8, 40.0);
    // Glow around bright pixels: strength, and how bright a pixel has to be.
    frame.globals.set_bloom(0.9, 0.55);
}
```

- There is room for 24 lights of both kinds together. All four return false when it is full.
- Without `set_shading`, a light reaches all sides of a thing alike. It is flat shading, with one normal per
  triangle, and leaves out the `GUN`, `SOFT` and `EMISSIVE` vertices.
- Lights shine through walls. Only the sun casts shadows.
- The interface does not glow, and no glow falls on it.

## Screen effects

All of them start over with each frame. 0 is off, except where it says otherwise:

```rust
use hotn::prelude::*;

fn old_television(frame: &mut Frame, hurt: f32) {
    let g = &mut frame.globals;
    g.set_scanlines(0.3);
    g.set_noise(0.15);
    g.set_color_split(0.2);
    g.set_red_edges(hurt);
    g.set_tint(vec3(0.7, 1.0, 0.8), 0.3);
    g.set_brightness(1.1); // 1 is normal
}
```

There are also `set_tearing`, `set_roll`, `set_blocks` and `set_fade`. Fog is `set_fog`, and settled snow is `set_snow`.

## Filters

![The same fight as ASCII letters, comic dots, a blueprint, on an old handheld console, in pencil and through a heat camera](images/filters.png)

A filter turns the finished picture into something else. Like the effects above, it holds for one frame:

```rust
use hotn::prelude::*;

fn as_letters(frame: &mut Frame) {
    frame.globals.set_filter(Filter::Ascii, 1.0); // 0.5 shows half of each
    frame.globals.set_filter_size(8.0); // larger letters. Leave it out for the normal size
}
```

There are `Ascii`, `Dots`, `Handheld`, `Tube`, `Blueprint`, `Pencil` and `Heat`. Text and the rest of the interface stay
readable. The effects above come first, so `set_tint` in green makes green letters.

For one of your own, write a function `effect` in WGSL, the shader language of browsers. It is called for every pixel of
the screen, and says which colour goes there:

```rust
use hotn::prelude::*;

const UNDER_WATER: &str = "
fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let wave = sin(at.y * 0.1 + seconds() * 3.0) * values().x;
    let seen = picture_at(at + vec2<f32>(wave, 0.0)) * vec3<f32>(0.5, 0.9, 1.0);
    return mix(seen, color, interface_at(at));
}";

/// Once, at the start.
fn begin(gfx: &mut Gfx) -> Result<Filter, String> {
    gfx.add_filter(UNDER_WATER)
}

/// For each frame.
fn draw(frame: &mut Frame, under_water: Filter) {
    frame.globals.set_filter(under_water, 1.0);
    frame.globals.set_filter_values([4.0, 0.0, 0.0, 0.0]); // how far it sways
}
```

`at` is a place on the small picture, and `color` is what is there. `picture_at` gives you any other place. The
documentation of `hotn::filter` lists all functions that are there for you. If the code has a mistake, `add_filter`
returns an error that says in which line.

## Speed

- The level mesh is tested in chunks of 64 triangles, in the order of its indices, and only chunks in view are
  drawn. So draw the whole level, with `draw_level`. Keep triangles that are near each other together in the
  index list, or the chunks get too big to leave out.
- While the level wobbles (`virus[1]`), all of it is drawn.
- The other lists are drawn as they are, so leave out what is far out of view yourself.
- Every light is worked out for every pixel, so add only those near the camera. Bloom has a small fixed cost.
- Textures without transparent texels make shadows cheaper.
- A smaller radius in `set_sun` draws less.

## `Globals`

Most fields have a method that fills them in. This is what is in them, for the rest:

| Field | Values |
|---|---|
| `view_proj`, `gun_proj` | Camera matrices. `look` sets the first |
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
| `look` | Set by `set_filter`, `set_filter_size` and `set_filter_values` |

## Infection and ruin

![A hall where a green and black chessboard replaces parts of the walls](images/infection.png)

`virus`, `spread`, `circles` and `refuge` drive the "infection", which turns parts of the world into a chessboard.
It comes from the game Breakpoint, where hotn began, and so do the names. All of it is off by default.

A `LevelVertex` has a life: it is drawn from one level of ruin up to another, so one mesh can hold a place
both whole and ruined. `Level` and `LevelVertex::from`
make plain ones that never change, and `LevelVertex::new` has everything.

## Collision

`hotn::collide` keeps things from passing through each other. It takes the triangles you draw anyway, so nothing has to
be marked as solid:

```rust
use hotn::prelude::*;

fn start(level: &Level) -> World {
    let mut world = World::from_level(level); // the one you draw
    world.add(Body::player(vec3(0.0, 0.0, 5.0))); // where the feet are
    world.add(Body::ball(vec3(0.0, 4.0, 0.0), 0.3));
    world
}

fn every_frame(world: &mut World, frame: &mut Frame, walk: Vec3, jump: bool, seconds: f32) {
    let me = &mut world.bodies[0];
    me.walk(walk); // metres per second
    if jump {
        me.jump(1.1); // metres high, and only from the ground
    }
    world.set_moving(&frame.solid); // cars, doors, lifts: before the bodies themselves are drawn
    world.step(seconds);
    frame.look(&Camera::turned(world.bodies[0].eye(), 0.0, 0.0), (480.0, 270.0));
    frame.shapes(Light::day()).ball(&world.bodies[1], WHITE, Vec3::ONE);
}
```

- A `Body` is a ball or an upright capsule. Players climb steps up to `climb`, stand still on gentle slopes and slide
  along walls. Balls roll, bounce, and turn by themselves: draw them with `turn`.
- Fast bodies move in small steps, so they do not jump through thin walls. A *moving* thing that travels more than a
  body's radius in one frame can still end up around it.
- Everything in the level mesh is solid, also parts that have fallen to ruin. For things
  that people can walk through, give `World` a level of its own without them.
- What moves pushes bodies out of its way, but does not carry along whoever stands on it, except up and down.
- `is_free` tells whether there is room for a body, for one before you put something new there.
- Boxes do not tumble. Everything that moves freely is round.

## Liquids

`hotn::liquid` pours water, slime and lava. They run over the triangles of a `World`, so set up the collision first:

```rust
use hotn::prelude::*;

fn start(world: &World) -> Liquid {
    // The corners of the place it stays in, and the size of a drop. What leaves the place is gone.
    let mut water = Liquid::water(world, vec3(-3.0, 0.0, -3.0), vec3(3.0, 4.0, 3.0), 0.1);
    water.fill(vec3(-1.0, 0.0, -1.0), vec3(1.0, 0.5, 1.0)); // a pool to begin with
    water
}

fn every_frame(water: &mut Liquid, world: &mut World, frame: &mut Frame, seconds: f32) {
    water.pour(vec3(0.0, 3.0, 0.0), 0.15, vec3(0.0, -2.0, 0.0), seconds); // from where, how wide, how fast
    world.step(seconds);
    water.step(seconds, &mut world.bodies); // light bodies swim, heavy ones sink
    water.draw(frame, Light::day()); // after `frame.look`, because it sorts by distance
}
```

- `Liquid::slime` and `Liquid::lava` make the other two. Change `color`, `cloudy`, `thick`, `foam`, `glows` and `weight`
  for your own: honey is orange, thick and does not foam.
- Lava glows, but it does not light up what is around it. Put a lamp above it.
- Time grows with the number of drops: about 2 ms for 2000 of them, and 1 ms more for the skin. Drops twice as large
  need eight times fewer. `limit` lets the oldest go when there are too many.
- It knows the level, not what moves. Lifts and doors go through it, bodies push it aside.
- `height` tells how high it stands somewhere, and `splash` pushes it away from a point.

## Sound

`cx.sound` plays sounds. Make them once, at the start, and play them as often as you like:

```rust,no_run
use hotn::prelude::*;

struct Sounds {
    coin: Sound,
    zap: Sound,
    door: Sound,
    tune: Sound,
}

fn start() -> Result<Sounds, String> {
    Ok(Sounds {
        // Ready-made: jump, step, land, hit, coin, power_up, laser, explosion, splash and click.
        coin: Sound::coin(),
        // Made from a few numbers.
        zap: Synth { wave: Wave::Saw, pitch: 1200.0, slide: -9.0, fade: 0.3, ..Synth::default() }.sound(),
        // From a file.
        door: Sound::from_wav(&std::fs::read("door.wav").map_err(|e| e.to_string())?)?,
        // Written down in letters.
        tune: Tune::new(120.0)
            .part(Wave::Square, "c5 - e g | a - g .")?
            .part(Synth { wave: Wave::Triangle, volume: 0.5, ..Synth::default() }, "c3 . g . | f . c .")?
            .part(Wave::Noise, "k h s h")?
            .sound(),
    })
}

fn every_frame(sounds: &Sounds, cx: &mut Context, found: bool, robot: Vec3) {
    cx.sound.music(&sounds.tune, 1.0); // nothing happens if it plays already
    if found {
        cx.sound.play(&sounds.coin);
    }
    if cx.input.clicked() {
        cx.sound.play_at(&sounds.zap, robot); // quieter with distance, and from its side
        cx.sound.play_with(&sounds.door, Play { volume: 0.5, pitch: 0.8, ..Play::default() });
    }
}
```

- In a `Tune`, everything between spaces is a step, and two steps are a beat. `c4`, `f#5` and `eb3` are notes, `c4+e+g` are
  several, `-` holds a note, `.` is silence, and `k`, `s` and `h` are drums. Short parts repeat until the longest is over.
- `play_with` returns a `Voice`. With `repeat: true` it goes on until `stop`, and `change` moves it or changes its pitch while
  it plays, for engines and waterfalls.
- `cx.look` puts the ears where the camera is.
- `set_echo` makes a room, `set_muffled` puts you under water or behind a door, and `set_crushed` takes bits away until it sounds
  like an old console. Unlike the effects for the picture, they stay until you change them.
- `set_volume` and `set_music_volume` are for the settings of a game, and `pause` is for its menu.
- There is room for 64 sounds at once. After that, the quietest one stops.
- Browsers stay silent until someone clicks, taps or presses a key. Then the music begins, and what was played once before is left out.
- Without speakers, a program goes on without sound. `cx.sound.problem()` says why.
- On Linux it plays through ALSA, which PipeWire and PulseAudio also listen to. Where programs cannot find `libasound.so.2`, as on
  NixOS, put the folder of `alsa-lib` into `LD_LIBRARY_PATH`.
- WAV is the only kind of file it reads. For others, decode them with a crate of your choice and use `Sound::from_samples`.

Without the app, make a `Mixer::new()`, and call `listen` and `update` in every frame. For the sound of a video,
`Mixer::offscreen()` mixes into memory, frame by frame like `Gfx::offscreen`:

```rust
use hotn::prelude::*;

fn soundtrack() -> Vec<u8> {
    let mixer = Mixer::offscreen();
    for frame in 0..300 {
        if frame % 60 == 0 {
            mixer.play(&Sound::hit());
        }
        mixer.update(1.0 / 60.0);
    }
    mixer.recording().to_wav()
}
```

## In a browser

Programs that use `hotn::app` need no changes. This turns an example into one page that needs no server or other files, with
WebGPU, or WebGL 2 where that is missing:

```sh
examples/web/build.sh game.html game
```

It asks for `wasm-bindgen-cli` if that is missing. For your own program, build for `wasm32-unknown-unknown`, run
`wasm-bindgen` on the result, and load it from a page. The canvas goes at the end of the page, so give it a size in CSS.
Errors appear in the browser's console, and in the element with the id `message` if there is one.

`App::canvas` draws on a canvas that is on the page already, and `App::ended` tells you when it stops, and why.

Without the app, `Gfx::for_canvas(canvas, (width, height)).await` takes the place of `Gfx::for_window`.

- `draw` cannot return the picture, and `set_vsync` changes nothing.
- `set_stretched(true)` lets the browser do most of the scaling, which is much faster without a graphics card. The canvas
  then needs a size in CSS and `image-rendering: pixelated`.
- With winit, use `ControlFlow::Wait` and `request_redraw` after each frame. `Poll` makes Firefox several times slower.
- The shaders are the same files. `build.rs` lists the few lines that differ, and stops if it cannot find one of them.
- `examples/web/build.sh` without a name builds `fly`. Add `#snow` or another scene's name to its address to start there.

## Source files

| File | What it does |
|---|---|
| `src/gfx.rs` | `Frame`, `Globals`, `Vertex`, `LevelVertex`, and what the two below share |
| `src/app.rs` | Window, input and the loop around it, for the feature `window` |
| `src/camera.rs` | `Camera` |
| `src/texture.rs` | Makes textures |
| `src/vulkan.rs` | `Gfx` on Vulkan: device, swapchain, textures, the passes |
| `src/web.rs` | `Gfx` in browsers, on WebGPU or WebGL 2 |
| `src/cull.rs` | Finds the parts of the level that a picture can show |
| `src/mesh.rs` | `Level`, `Light`, and what builds triangles: `Builder` (boxes, balls, turned shapes), `sprite`, `beam`, `cone`, and `Ui` (rectangles, text) |
| `src/collide.rs` | Keeps players and balls from passing through things |
| `src/liquid.rs` | Water, slime and lava |
| `src/sound.rs` | `Sound`, `Synth` and `Tune`: sounds from numbers, letters and files |
| `src/mixer.rs` | `Mixer`, which plays them, with places, fades and effects |
| `src/speaker.rs` | Brings that to the speakers |
| `src/font.rs` | 5x7 pixel font: A-Z, 0-9, punctuation and Polish letters, drawn as capitals |
| `python` | The package for Python, made with pyo3 and maturin |
| `js` | The package for JavaScript, made with wasm-bindgen |
| `shaders/scene.wgsl` | Everything in the scene and the interface |
| `shaders/post.wgsl` | Scaling, dithering and screen effects |
