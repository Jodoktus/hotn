# hotn

**Hack old things new.** A small 3D renderer in Rust that looks like an old console and runs on Vulkan, or in a browser.

![A street at night, with neon signs and lit windows mirrored in the wet road](docs/images/street.png)

| | |
|---|---|
| ![A temple in low sun, with long shadows](docs/images/temple.png) | ![A stage with coloured spotlights](docs/images/stage.png) |
| ![A cabin in the snow at night](docs/images/snow.png) | ![Glowing cubes over dark water](docs/images/neon.png) |

## What it does

- **Old look:** big square pixels, 15-bit colour with dithering, scanlines, tearing and other screen damage
- **New light:** point lights, spotlights with visible beams, highlights, bloom and sun shadows
- **Reflections:** a mirror plane for polished floors, water and puddles
- **Weather and decay:** fog, settled snow, and levels that fall to ruin
- **Two backends, one API:** Vulkan 1.0 on the desktop, WebGPU or WebGL 2 in browsers
- **Easy to build:** no Vulkan SDK needed, cargo compiles the shaders

## Try it

You need [Rust](https://rustup.rs) and a graphics driver with Vulkan.

```sh
git clone https://github.com/Jodoktus/hotn
cd hotn
cargo run --release --example fly
```

This flies through the scenes above. WASD moves, dragging looks around, 1 to 6 change the scene, and F hides the frame rate.

| Example | What it does |
|---|---|
| `fly` | Fly through six scenes. `examples/web/build.sh` turns it into a page for browsers |
| `cube` | The smallest complete program, a good place to start reading |
| `gallery -- pictures` | Saves the six scenes as pictures in the folder `pictures` |
| `bench` | Measures milliseconds per frame |

## Use it

```toml
[dependencies]
hotn = { git = "https://github.com/Jodoktus/hotn" }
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

[The guide](docs/GUIDE.md) covers the rest: textures, lights, shadows, mirrors, browsers and speed.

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
