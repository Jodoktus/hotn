# hotn

**Hack old things new.** A small 3D renderer that looks like an old console and runs on Vulkan, or in a browser.
It is written in Rust, and you can use it from Rust, Python and JavaScript.

**[Try it in your browser](https://jodoktus.github.io/hotn/)**

![A city at night, with lit towers, traffic and wet streets](docs/images/city.png)

| | |
|---|---|
| ![A temple in low sun, with long shadows](docs/images/temple.png) | ![A stage with coloured spotlights](docs/images/stage.png) |
| ![A cabin in the snow at night](docs/images/snow.png) | ![A street at night, with neon signs and lit windows mirrored in the wet road](docs/images/street.png) |
| ![Glowing cubes over dark water](docs/images/neon.png) | ![A hall that turns into a green and black chessboard](docs/images/infection.png) |

![Green signs falling like rain over a wet floor, and spelling HOTN](docs/images/rain.png)

![Someone in a yellow raincoat walks across a square at night](docs/images/walk.png)

![A sunny yard with striped balls, coloured stairs, slopes and a turning arm](docs/images/play.png)

![Two fighters on a wooden stage at sunset, one kicking the other](docs/images/fight.png)

![Slime, water and lava pour out of three pipes into stone basins and run over](docs/images/liquid.png)

## What it does

- **Old look:** big square pixels, 15-bit colour with dithering, scanlines, tearing and other screen damage
- **Filters:** the picture as ASCII letters, comic dots, a blueprint, a pencil drawing and more, or through a few lines of
  shader code of your own
- **New light:** point lights, spotlights with visible beams, highlights, bloom and sun shadows
- **Reflections:** a mirror plane for polished floors, water and puddles
- **Weather and decay:** fog, settled snow, and levels that fall to ruin
- **Collision:** players and balls that do not pass through the level, moving things or each other
- **Liquids:** water, slime and lava that pour, splash, fill what they run into and carry what is light enough
- **Sound:** beeps, bangs and music made from a few numbers and letters, or your own WAV files, heard from where they happen
- **Two backends, one API:** Vulkan 1.0 on the desktop, WebGPU or WebGL 2 in browsers
- **Easy to build:** no Vulkan SDK needed, cargo compiles the shaders

## Try it

You need [Rust](https://rustup.rs) and a graphics driver with Vulkan.

```sh
git clone https://github.com/Jodoktus/hotn
cd hotn
cargo run --release --example fly
```

This flies through the scenes above. WASD walks, Space jumps, dragging looks around, and a click or
tap throws a ball. G switches between walking and flying, the number keys change the scene, V goes
through the filters, and F hides the frame rate.

For the big one, start with `cargo run --release --example fly city`: a minute-long flight through a night city with a river,
traffic, trains and an airship. Take over whenever you like, and press C to hand the camera back.
For falling code that spells words, use `fly rain` instead, and `fly walk` for a walk in the rain.
`fly play` is a yard full of balls, stairs and slopes to try the collision, and `fly fight` is a duel at sunset.
`fly liquid` has three basins that run over. Throw balls into them.

| Example | What it does |
|---|---|
| `fly` | Walk or fly through eleven scenes and a city. `examples/web/build.sh` turns it into a page for browsers |
| `hello` | The smallest program, a good place to start reading |
| `game` | A small game to build on: walk, jump and throw balls |
| `sound` | Plays all the ready-made sounds and a tune, or saves them as a file |
| `cube` | Lights, a mirror and a shadow, in a window of its own instead of `hotn::app` |
| `gallery -- pictures` | Saves all scenes as pictures in the folder `pictures` |
| `bench` | Measures milliseconds per frame |

## Use it

```sh
cargo add hotn --git https://github.com/Jodoktus/hotn
```

This is a whole program, with a window, a texture, a lamp, a turning box and text:

```rust,no_run
use hotn::prelude::*;

fn main() -> Result<(), String> {
    hotn::app::run(
        "Hello",
        // Once, at the start: two textures, a grey chessboard and plain red.
        |gfx| gfx.load_textures(&[texture::checker([210; 3], [90; 3], 8), texture::plain([230, 60, 50])]),
        // Then for every frame.
        |tiles, cx| {
            let red = *tiles + 1;
            cx.look(&Camera::new(vec3(0.0, 2.0, 5.0), vec3(0.0, 0.5, 0.0)));
            cx.frame.lamp(vec3(cx.time.cos() * 2.0, 2.0, cx.time.sin() * 2.0), 7.0, vec3(2.0, 1.1, 0.4));

            let mut shapes = cx.frame.shapes(Light::night());
            shapes.block(vec3(0.0, -0.1, 0.0), vec3(10.0, 0.2, 10.0), *tiles, Vec3::ONE);
            shapes.cube(&Mat4::from_rotation_y(cx.time), vec3(0.0, 0.6, 0.0), Vec3::ONE, red, Vec3::ONE);

            cx.ui().center(12.0, 2.0, [1.0, 0.8, 0.4, 1.0], "hello");
        },
    )
}
```

From there, [`examples/game.rs`](examples/game.rs) adds walking, jumping and throwing in about 100 lines. The same code runs
in a window and in a browser.

[The guide](docs/GUIDE.md) covers the rest: levels, textures, lights, shadows, mirrors, collision, sound, browsers and speed.

## Python and JavaScript

Both have everything above: shapes, lights, text, keys and mouse, collision, liquids and sound. The names are the same.

**[Python](python/README.md)** opens a window with Vulkan, or saves pictures without one:

```sh
pip install hotn
```

```python
import hotn
from hotn import Camera, Light, Mat4

def draw(state, cx):
    cx.look(Camera((0, 2, 5), (0, 0, 0)))
    cx.frame.shapes(Light.day()).cube(Mat4.rotation_y(cx.time), (0, 0, 0), (1, 1, 1))

hotn.run("Hello", None, draw)
```

**[JavaScript](js/README.md)** draws on any web page, and there is nothing to install
(or `npm install @jodoktus/hotn`):

```html
<!DOCTYPE html>
<body>
<script type="module">
import init, { run, Camera, Light, Mat4 } from "https://jodoktus.github.io/hotn/js/hotn.js";

await init();
await run(null, (state, cx) => {
  cx.look(new Camera([0, 2, 5], [0, 0, 0]));
  cx.frame.shapes(Light.day()).cube(Mat4.rotationY(cx.time), [0, 0, 0], [1, 1, 1]);
});
</script>
```

[Play a small game in JavaScript](https://jodoktus.github.io/hotn/js/game.html), or read it in
[`js/examples/game.html`](js/examples/game.html). [`python/examples/game.py`](python/examples/game.py) is the same in Python.

## Good to know

- hotn is young, and its API can still change.
- Only the sun casts shadows, there is one mirror plane, and a frame has room for 24 lights.
- It has been tested with software drivers on Linux, and its sound on Linux and in Chromium. Reports from real graphics cards,
  Windows and phones are welcome.

## Tests

```sh
cargo test --release
```

They draw real pictures without a window, so they need a Vulkan driver. A software one is enough, such as
`mesa-vulkan-drivers` on Debian and Ubuntu.

For Python, install it with `pip install ./python`, then run `python python/tests/test_hotn.py`. For JavaScript, run `js/build.sh`
and then `node --test js/tests/hotn.test.js`.

## License

[MIT](LICENSE)
