"""Saves a picture without opening a window: `python picture.py picture.png`."""
import sys

from hotn import MIRROR, Camera, Frame, Gfx, Light, Mat4, texture

gfx = Gfx(1280, 720)
tiles = gfx.load_textures([texture.checker((60, 60, 75), (25, 25, 35), 4), texture.plain((220, 70, 60)), texture.plain((70, 130, 230))])

frame = Frame()
frame.look(Camera((0, 1.7, 6), (0, 0.8, 0)), gfx.size)
frame.set_mirror((0, 0, 0), (0, 1, 0), 0.6)
frame.set_bloom(0.6)
frame.set_shading(1, 0.8, 30)
frame.lamp((-1.6, 2.2, 1.2), 7, (2.2, 1.1, 0.5))
frame.lamp((1.8, 1.8, 1.0), 6, (0.4, 0.8, 2.2))

shapes = frame.shapes(Light.night())
shapes.block((0, -0.1, 0), (14, 0.2, 14), tiles | MIRROR)
shapes.cube(Mat4.translation((-1.1, 0.6, 0)) @ Mat4.rotation_y(0.6), (0, 0, 0), (1.2, 1.2, 1.2), tiles + 1)
shapes.sphere(Mat4.translation((1.1, 0.8, 0)), 0.8, tiles + 2)
frame.overlay(gfx.size).center(16, 2, (1.0, 0.85, 0.5), "hotn in python")

path = sys.argv[1] if len(sys.argv) > 1 else "picture.png"
gfx.save(frame, path)
print(f"{path}, drawn by {gfx.gpu_name}")
