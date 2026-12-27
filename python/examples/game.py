"""A small game to start from: walk, jump, throw balls, and fill a basin with water.

WASD to walk, Space to jump, drag to look around, right click or F to throw, Escape to close.
"""
from math import cos, sin

import hotn
from hotn import Body, Camera, Level, Light, Liquid, Mat4, Shapes, World, texture

LIGHT = Light.day()


class Game:
    """Everything the game remembers from one frame to the next."""

    def __init__(self, gfx):
        self.tiles = gfx.load_textures([texture.checker((225, 220, 205), (120, 130, 150), 8)])
        # What stands still is drawn from here, and is solid, too.
        b = Shapes(LIGHT)
        b.block((0, -0.5, 0), (24, 1, 24), self.tiles)
        for x, z, wide, deep in [(0, -12, 24, 0.4), (0, 12, 24, 0.4), (-12, 0, 0.4, 24), (12, 0, 0.4, 24)]:
            b.block((x, 1, z), (wide, 2, deep), tint=(0.75, 0.35, 0.28))
        for step in range(6):
            high = 0.3 * (step + 1)
            b.block((-4 + step * 0.8, high / 2, -6), (0.8, high, 3), tint=(0.3, 0.55, 0.9))
        # A basin.
        for x, z, wide, deep in [(5, -7, 4.4, 0.2), (5, -3, 4.4, 0.2), (3, -5, 0.2, 3.8), (7, -5, 0.2, 3.8)]:
            b.block((x, 0.4, z), (wide, 0.8, deep), tint=(0.8, 0.8, 0.75))
        level = Level(b)
        gfx.set_level(level)

        self.world = World(level)
        self.me = self.world.add(Body.player((0, 0.1, 8)))
        self.balls = []
        self.water = Liquid.water(self.world, (0, 0, -10), (10, 4, 0), 0.22)
        self.yaw = self.pitch = 0.0

    def draw(self, cx):
        keys, frame = cx.input, cx.frame
        if keys.pressed("escape"):
            cx.quit()
        if keys.mouse_down:
            x, y = keys.mouse_moved
            self.yaw -= x * 0.008
            self.pitch = min(max(self.pitch + y * 0.008, -1.5), 1.5)

        # Walk and jump.
        side, ahead = keys.wasd
        s, c = sin(self.yaw), cos(self.yaw)
        self.me.walk(((c * side + s * ahead) * 4, 0, (s * side - c * ahead) * 4))
        if keys.pressed("space"):
            self.me.jump(1.1)

        # Throw.
        camera = Camera.turned(self.me.eye, self.yaw, self.pitch)
        if keys.right_clicked or keys.pressed("f"):
            ball = Body.ball([e + a * 0.7 for e, a in zip(camera.eye, camera.ahead)], 0.25)
            ball.speed = [a * 12 for a in camera.ahead]
            if self.world.is_free(ball):
                self.balls.append(self.world.add(ball))

        cx.look(camera)
        frame.set_fog((0.42, 0.66, 0.90), 30, 120)
        frame.set_sun(LIGHT.dir, (0, 0, 0), 18, 0.55)
        frame.draw_level()

        # An arm that turns. Whatever is in the frame now pushes bodies out of its way.
        shapes = frame.shapes(LIGHT)
        shapes.cube(Mat4.rotation_y(cx.time), (0, 0.4, 0), (6, 0.3, 0.3), tint=(0.9, 0.2, 0.2))
        self.world.set_moving(frame)
        self.world.step(cx.seconds)

        if len(self.water.drops) < 900:
            self.water.pour((5, 2.5, -5), 0.3, (0, -2, 0), cx.seconds)
        self.water.step(cx.seconds, self.world)
        self.water.draw(frame, LIGHT)

        for ball in self.balls:
            shapes.ball(ball, self.tiles, (1.0, 0.7, 0.2))
        cx.ui().center(cx.size[1] - 20, 1, (1, 1, 1), "wasd to walk, space to jump, drag to look, f to throw")


hotn.run("Game", Game, Game.draw)
