"""The smallest program: a turning box on a tiled floor, under a lamp."""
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
