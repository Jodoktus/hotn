"""A small game to start from: walk, jump, throw balls, and fill a basin with water, with sounds and a tune.

WASD to walk, Space to jump, drag to look around, right click or F to throw, M for the music, Escape to close.
"""
from math import cos, dist, hypot, sin

import hotn
from hotn import Body, Camera, Level, Light, Liquid, Mat4, Shapes, Sound, Tune, World, texture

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

        # Sounds are made once, and played often.
        self.step, self.jump, self.land, self.bounce = Sound.step(), Sound.jump(), Sound.land(), Sound.hit()
        self.throw = Sound.synth("noise", pitch=700, slide=9, fade=0.15, volume=0.25)
        # Letters are notes, and k, s and h are drums. Short parts repeat themselves.
        tune = Tune(132)
        tune.part("pulse", "a4 - c5 e | d - c b4 | c5 - a4 - | e - . . | f4 - a c5 | b4 - g - | a4 - - - | . . . .", volume=0.14)
        tune.part("triangle", "a2 . a . | g . g . | f . f . | e . e . | d . d . | e . e . | a . a . | a . g .", volume=0.35)
        tune.part("noise", "k h s h k k s h", volume=0.08)
        self.tune, self.music = tune.sound(), True
        self.stride = 0.0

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
        if keys.pressed("space") and self.me.jump(1.1):
            cx.sound.play(self.jump)
        if self.me.grounded:
            self.stride -= hypot(side, ahead) * 4 * cx.seconds
            if self.stride < 0:
                self.stride += 1.9
                cx.sound.play(self.step, volume=0.7)

        # Throw.
        camera = Camera.turned(self.me.eye, self.yaw, self.pitch)
        if keys.right_clicked or keys.pressed("f"):
            ball = Body.ball([e + a * 0.7 for e, a in zip(camera.eye, camera.ahead)], 0.25)
            ball.speed = [a * 12 for a in camera.ahead]
            if self.world.is_free(ball):
                self.balls.append(self.world.add(ball))
                cx.sound.play(self.throw)

        cx.look(camera)
        frame.set_fog((0.42, 0.66, 0.90), 30, 120)
        frame.set_sun(LIGHT.dir, (0, 0, 0), 18, 0.55)
        frame.draw_level()

        # An arm that turns. Whatever is in the frame now pushes bodies out of its way.
        shapes = frame.shapes(LIGHT)
        shapes.cube(Mat4.rotation_y(cx.time), (0, 0.4, 0), (6, 0.3, 0.3), tint=(0.9, 0.2, 0.2))
        self.world.set_moving(frame)
        # Whoever is stopped or turned around in one step has hit something.
        before, fell = [ball.speed for ball in self.balls], not self.me.grounded and self.me.speed[1] < -2
        self.world.step(cx.seconds)
        if fell and self.me.grounded:
            cx.sound.play(self.land)
        for ball, speed in zip(self.balls, before):
            hard = dist(ball.speed, speed)
            if hard > 1.5:
                cx.sound.play(self.bounce, place=ball.pos, volume=min(hard / 10, 1), pitch=0.8 + hard * 0.03)

        # It plays already most of the time, and then nothing happens.
        if keys.pressed("m"):
            self.music = not self.music
        if self.music:
            cx.sound.music(self.tune, 0.5)
        else:
            cx.sound.stop_music(0.5)

        if len(self.water.drops) < 900:
            self.water.pour((5, 2.5, -5), 0.3, (0, -2, 0), cx.seconds)
        self.water.step(cx.seconds, self.world)
        self.water.draw(frame, LIGHT)

        for ball in self.balls:
            shapes.ball(ball, self.tiles, (1.0, 0.7, 0.2))
        cx.ui().center(cx.size[1] - 20, 1, (1, 1, 1), "wasd to walk, space to jump, drag to look, f to throw, m for music")


hotn.run("Game", Game, Game.draw)
