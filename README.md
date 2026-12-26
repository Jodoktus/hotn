# hotn

**Hack old things new.** A small 3D renderer in Rust that looks like an old console and runs on Vulkan, or in a browser.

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

## What it does

- **Old look:** big square pixels, 15-bit colour with dithering, scanlines, tearing and other screen damage
- **New light:** point lights, spotlights with visible beams, highlights, bloom and sun shadows
- **Reflections:** a mirror plane for polished floors, water and puddles
- **Weather and decay:** fog, settled snow, and levels that fall to ruin
- **Collision:** players and balls that do not pass through the level, moving things or each other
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
tap throws a ball. G switches between walking and flying, the number keys change the scene, and F hides the frame rate.

For the big one, start with `cargo run --release --example fly city`: a minute-long flight through a night city with a river,
traffic, trains and an airship. Take over whenever you like, and press C to hand the camera back.
For falling code that spells words, use `fly rain` instead, and `fly walk` for a walk in the rain.
`fly play` is a yard full of balls, stairs and slopes to try the collision.

| Example | What it does |
|---|---|
| `fly` | Walk or fly through nine scenes and a city. `examples/web/build.sh` turns it into a page for browsers |
| `cube` | The smallest complete program, a good place to start reading |
| `gallery -- pictures` | Saves all scenes as pictures in the folder `pictures` |
| `bench` | Measures milliseconds per frame |

## Use it

```toml
[dependencies]
hotn = "0.1"
```

```rust
// Window, size, vsync, Vulkan's validation layer.
let mut gfx = hotn::gfx::Gfx::new(Some(&window), (1280, 720), true, false)?;
gfx.set_textures(&hotn::font::textures())?;

let mut frame = hotn::gfx::Frame::default();
loop {
    frame.clear();
    // Set the camera and lights in frame.globals, and put triangles in frame.solid.
    gfx.draw(&mut frame, false)?;
}
```

[The guide](docs/GUIDE.md) covers the rest: textures, lights, shadows, mirrors, collision, browsers and speed.

## Good to know

- hotn is young, and its API can still change.
- Only the sun casts shadows, there is one mirror plane, and a frame has room for 24 lights.
- It has been tested with software drivers on Linux. Reports from real graphics cards, Windows and phones are welcome.

## Tests

```sh
cargo test --release
```

They draw real pictures without a window, so they need a Vulkan driver. A software one is enough, such as
`mesa-vulkan-drivers` on Debian and Ubuntu.

## License

[MIT](LICENSE)
