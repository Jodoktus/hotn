# hotn for JavaScript

**Hack old things new.** A small 3D renderer that looks like an old console, with light that no old console had. This is the
[Rust engine](https://github.com/Jodoktus/hotn) with a JavaScript face: old look, lamps and shadows, mirrors, collision, liquids
and sound, on any web page. It draws with WebGPU, or with WebGL 2 where there is none.

![A city at night, with lit towers, traffic and wet streets](https://raw.githubusercontent.com/Jodoktus/hotn/main/docs/images/city.png)

## Use it

This is a whole web page. Save it as `hello.html` and open it, there is nothing to install:

```html
<!DOCTYPE html>
<meta charset="utf-8">
<title>Hello</title>
<body style="background: black">
<script type="module">
import init, { run, Camera, Light, Mat4, Texture } from "https://jodoktus.github.io/hotn/js/hotn.js";

function start(gfx) {
  // Once, at the start: a grey chessboard and plain red.
  const tiles = gfx.loadTextures([Texture.checker([210, 210, 210], [90, 90, 90], 8), Texture.plain([230, 60, 50])]);
  return { tiles, red: tiles + 1 };
}

function draw({ tiles, red }, cx) {
  // Then for every frame.
  cx.look(new Camera([0, 2, 5], [0, 0.5, 0]));
  cx.frame.lamp([Math.cos(cx.time) * 2, 2, Math.sin(cx.time) * 2], 7, [2.0, 1.1, 0.4]);

  const shapes = cx.frame.shapes(Light.night());
  shapes.block([0, -0.1, 0], [10, 0.2, 10], tiles);
  shapes.cube(Mat4.rotationY(cx.time), [0, 0.6, 0], [1, 1, 1], red);

  cx.ui().center(12, 2, [1.0, 0.8, 0.4], "hello");
}

await init();
await run(start, draw);
</script>
```

To draw on a canvas of your own, give it a size in CSS and call `run(start, draw, { canvas })`.

[The examples](https://github.com/Jodoktus/hotn/tree/main/js/examples) go on from there. `game.html` has walking, jumping,
throwing balls, and a basin that fills with water. [Play it](https://jodoktus.github.io/hotn/js/game.html).

## Filters

`cx.frame.setFilter("ascii")` turns the picture into letters. There are also `dots`, `handheld`, `tube`, `blueprint`,
`pencil` and `heat`, and `gfx.addFilter(code)` adds your own. The [guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md#filters)
says how to write one.

## Sound

```js
const coin = Sound.coin(); // or jump, step, land, hit, powerUp, laser, explosion, splash, click
const zap = Sound.synth({ wave: "saw", pitch: 1200, slide: -9, fade: 0.3 });
const tune = new Tune(120).part("square", "c5 - e g | a - g .").part("noise", "k h s h").sound();

// In draw:
cx.sound.music(tune);
cx.sound.play(coin);
cx.sound.play(zap, { place: [3, 1, 0], volume: 0.5 });
```

Browsers stay silent until someone clicks, taps or presses a key. `Sound.fromWav` reads files. The
[guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md#sound) has the rest.

## With npm

For tools such as Vite:

```sh
npm install @jodoktus/hotn
```

Then it is `import init, { run } from "@jodoktus/hotn"`.

## Build it yourself

You need [Rust](https://rustup.rs), Python 3, and the tools that `js/build.sh` asks for. The result is a folder that works
as an npm package:

```sh
git clone https://github.com/Jodoktus/hotn
hotn/js/build.sh my-app/hotn
cd my-app && npm install ./hotn
```

## Coming from the guide

[The guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md) is written for Rust, but names and order are the same here,
only in camelCase: `draw_level` is `drawLevel`. These things differ:

- Call `await init()` before anything else.
- A point, direction or colour is any three numbers: `[1, 2, 3]`.
- A matrix is 16 numbers from `Mat4`, gl-matrix or three.js. `Mat4.mul(a, b)` does `b` first.
- `tex` and `tint` can be left out.
- What is in `frame.globals` there is in `frame` here: `frame.setFog(..)`.
- A level comes from shapes: `const b = new Shapes(light)`, then `b.block(..)`, then `new Level(b)`.
- `world.add(body)` returns the body. Keep it, and move it with `body.walk(..)`. Set whole values: `body.pos = [0, 1, 0]`.
- Keys have names: `cx.input.pressed("space")`.
- `run` returns a promise. It is done after `cx.quit()`, and fails if something throws.
- It draws in browsers only. In Node, everything but `run` works, which helps with tests.

Editors know all names and what they do, because types come with it.

MIT licence.
