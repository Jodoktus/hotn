# hotn for Python

**Hack old things new.** A small 3D renderer that looks like an old console, with light that no old console had. This is the
[Rust engine](https://github.com/Jodoktus/hotn) with a Python face: old look, lamps and shadows, mirrors, collision and
liquids, in a window or straight into a picture.

![A city at night, with lit towers, traffic and wet streets](https://raw.githubusercontent.com/Jodoktus/hotn/main/docs/images/city.png)

## Install

You need Python 3.9 or newer, and a graphics driver with Vulkan.

```sh
pip install hotn
```

This is ready to use on Linux and Windows. Elsewhere pip builds it, which needs [Rust](https://rustup.rs) and takes a few
minutes. It has not been tested on a Mac.

## Use it

```python
from math import cos, sin

import hotn
from hotn import Camera, Light, Mat4, texture


def start(gfx):
    # Once, at the start: a grey chessboard and plain red.
    tiles = gfx.load_textures([texture.checker((210, 210, 210), (90, 90, 90), 8), texture.plain((230, 60, 50))])
    return tiles, tiles + 1


def draw(textures, cx):
    # Then for every frame.
    tiles, red = textures
    cx.look(Camera((0, 2, 5), (0, 0.5, 0)))
    cx.frame.lamp((cos(cx.time) * 2, 2, sin(cx.time) * 2), 7, (2.0, 1.1, 0.4))

    shapes = cx.frame.shapes(Light.night())
    shapes.block((0, -0.1, 0), (10, 0.2, 10), tiles)
    shapes.cube(Mat4.rotation_y(cx.time), (0, 0.6, 0), (1, 1, 1), red)

    cx.ui().center(12, 2, (1.0, 0.8, 0.4), "hello")


hotn.run("Hello", start, draw)
```

[The examples](https://github.com/Jodoktus/hotn/tree/main/python/examples) go on from there:

| Example | What it does |
|---|---|
| `hello.py` | The program above |
| `game.py` | Walk, jump, throw balls, and a basin that fills with water |
| `picture.py` | Saves a picture without opening a window |

## Filters

`cx.frame.set_filter("ascii")` turns the picture into letters. There are also `dots`, `handheld`, `tube`, `blueprint`,
`pencil` and `heat`, and `gfx.add_filter(code)` adds your own. The [guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md#filters)
says how to write one.

## Coming from the guide

[The guide](https://github.com/Jodoktus/hotn/blob/main/docs/GUIDE.md) is written for Rust, but names and order are the same here.
These things differ:

- A point, direction or colour is any three numbers: a tuple, a list or a numpy array.
- `tex` and `tint` can be left out.
- What is in `frame.globals` there is in `frame` here: `frame.set_fog(..)`.
- A level comes from shapes: `b = Shapes(light)`, then `b.block(..)`, then `Level(b)`.
- A model comes from `Model.open("thing.stl")`, or from bytes with `Model(..)`: `b.model(Mat4(), model.fit(2))`.
- `world.add(body)` returns the body. Keep it, and move it with `body.walk(..)`.
- Keys have names: `cx.input.pressed("space")`.
- `hotn.run` works once in each program, and only in the main thread.

Editors know all names and what they do, because type hints come with it.

MIT licence.
