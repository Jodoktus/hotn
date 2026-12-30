"""Draws real pictures without a window, so it needs a Vulkan driver. Run it with `python -m unittest`."""
import os
import tempfile
import unittest

import hotn
from hotn import WHITE, Body, Camera, Frame, Gfx, Level, Light, Liquid, Mat4, Mixer, Shapes, Sound, Tune, World, texture


def floor():
    b = Shapes(Light.day())
    b.block((0, -0.5, 0), (20, 1, 20))
    return Level(b)


class Pictures(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.gfx = Gfx(640, 360)

    def pixel(self, picture, x, y):
        i = (y * 640 + x) * 4
        return tuple(picture[i:i + 3])

    def test_boxes_are_where_they_should_be(self):
        frame = Frame()
        frame.look(Camera((0, 0, 4), (0, 0, 0)), self.gfx.size)
        frame.shapes(Light.day()).block((0, 0, 0), (1, 1, 1), WHITE, (1, 0.1, 0.1))
        self.assertEqual(frame.triangles, 12)
        picture = self.gfx.picture(frame)
        self.assertEqual(len(picture), 640 * 360 * 4)
        r, g, b = self.pixel(picture, 320, 180)
        self.assertTrue(r > 100 and g < 90 and b < 90, (r, g, b))
        self.assertLess(max(self.pixel(picture, 20, 20)), 20)

    def test_levels_textures_and_text(self):
        first = self.gfx.load_textures([texture.plain((0, 255, 0))])
        b = Shapes(Light.day())
        b.block((0, 0, 0), (50, 50, 1), first)
        self.gfx.set_level(Level(b))
        frame = Frame()
        frame.look(Camera((0, 0, 4), (0, 0, 0)), self.gfx.size)
        frame.draw_level()
        r, g, b = self.pixel(self.gfx.picture(frame), 320, 180)
        self.assertTrue(g > 100 and r < 60 and b < 60, (r, g, b))
        before = self.gfx.picture(frame)
        frame.overlay(self.gfx.size).center(20, 2, (1, 1, 1, 1), "hello")
        self.assertNotEqual(before, self.gfx.picture(frame))

    def test_finer_pictures(self):
        gfx = Gfx(960, 540)
        size = gfx.size
        gfx.set_lines(540)
        self.assertEqual((size, gfx.size), ((480, 270), (480, 270)))
        frame = Frame()
        frame.look(Camera((0, 0, 4), (0.3, 0.2, 0)), gfx.size)
        frame.shapes(Light.day()).block((0, 0, 0), (1, 1, 1), WHITE, (1, 0.1, 0.1))
        fine = gfx.picture(frame)
        gfx.set_lines(270)
        self.assertNotEqual(fine, gfx.picture(frame))

    def test_filters(self):
        frame = Frame()
        frame.look(Camera((0, 0, 4), (0, 0, 0)), self.gfx.size)
        frame.shapes(Light.day()).block((0, 0, 0), (1, 1, 1), WHITE, (1, 0.1, 0.1))
        plain = self.gfx.picture(frame)
        frame.set_filter("ascii", size=8)
        self.assertNotEqual(plain, self.gfx.picture(frame))
        own = self.gfx.add_filter("fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> { return values().xyz; }")
        frame.set_filter(own, values=(0, 1, 0, 0))
        self.assertEqual(self.pixel(self.gfx.picture(frame), 320, 180), (0, 255, 0))
        with self.assertRaisesRegex(ValueError, "ascii"):
            frame.set_filter("letters")
        with self.assertRaisesRegex(ValueError, "bracket"):
            self.gfx.add_filter("fn effect() {")
        with self.assertRaisesRegex(ValueError, "filter:1:"):
            self.gfx.add_filter("fn effect() { nothing(); }")

    def test_beams_and_smoke(self):
        frame = Frame()
        frame.look(Camera((0, 0, 4), (0, 0, 0)), self.gfx.size)
        frame.beam((-1, 0, 0), (1, 0, 0), 0.2, (0, 1, 0))
        frame.sprite((0, 1, 0), 0.4, (1, 0, 0))
        picture = self.gfx.picture(frame)
        r, g, b = self.pixel(picture, 320, 180)
        self.assertTrue(g > 100 and r < 60, (r, g, b))
        r, g, b = self.pixel(picture, 320, 98)
        self.assertTrue(r > 100 and g < 60, (r, g, b))
        self.assertLess(max(self.pixel(picture, 320, 270)), 20)

    def test_saves_files(self):
        with tempfile.TemporaryDirectory() as folder:
            path = os.path.join(folder, "a.png")
            self.gfx.save(Frame(), path)
            with open(path, "rb") as f:
                self.assertEqual(f.read(8), b"\x89PNG\r\n\x1a\n")
        with self.assertRaises(OSError):
            self.gfx.save(Frame(), os.path.join(folder, "gone", "a.png"))


class Things(unittest.TestCase):
    def test_sounds_are_mixed(self):
        mixer = Mixer.offscreen()
        flat = Sound.from_samples([0.5] * 4800, rate=48000)
        voice = mixer.play(flat, volume=0.5)
        mixer.change(voice, volume=1)
        self.assertTrue(mixer.is_playing(voice))
        mixer.update(0.2)
        self.assertFalse(mixer.is_playing(voice))
        heard = mixer.recording()
        self.assertEqual((heard.channels, heard.rate), (2, 48000))
        self.assertAlmostEqual(heard.seconds, 0.2, places=4)
        self.assertEqual((heard.samples[4000], heard.samples[-1]), (0.5, 0))
        # From the right.
        mixer.listen(Camera((0, 0, 0), (0, 0, -1)))
        mixer.play_at(flat, (2, 0, 0))
        mixer.update(0.05)
        left, right = mixer.recording().samples[-2:]
        self.assertLess(left, right * 0.7)
        self.assertIsNone(mixer.problem)

    def test_sounds_from_numbers_letters_and_files(self):
        beep = Sound.synth("saw", pitch=900, slide=-3, fade=0.4)
        self.assertAlmostEqual(beep.seconds, 0.4, places=2)
        self.assertGreater(Sound.coin().plus(beep, after=1).seconds, 1.3)
        again = Sound.from_wav(beep.to_wav())
        self.assertEqual(len(again.samples), len(beep.samples))
        tune = Tune(120).part("triangle", "c4 e g+b -").part("noise", "k h", volume=0.2)
        self.assertEqual(tune.sound().seconds, 1)
        for wrong in (lambda: Sound.synth("sinus"), lambda: tune.part("sine", "c4 x"), lambda: Sound.from_wav(b"MP3"), lambda: Sound.from_samples([1], 3)):
            self.assertRaises(ValueError, wrong)

    def test_a_player_lands_and_jumps(self):
        world = World(floor())
        me = world.add(Body.player((0, 2, 0)))
        self.assertFalse(me.jump(1))
        for _ in range(120):
            world.step(1 / 60)
        self.assertTrue(me.grounded)
        self.assertAlmostEqual(me.foot[1], 0, places=2)
        me.walk((0, 0, -4))
        self.assertTrue(me.jump(1))
        world.step(1 / 60)
        self.assertLess(me.pos[2], 0)
        self.assertGreater(me.foot[1], 0)

    def test_the_world_knows_its_bodies(self):
        world = World()
        ball = Body.ball((0, 0, 0), 0.5)
        self.assertIs(world.add(ball), ball)
        self.assertEqual(world.bodies, (ball,))
        with self.assertRaises(ValueError):
            world.add(ball)
        world.remove(ball)
        self.assertEqual(world.bodies, ())
        with self.assertRaises(ValueError):
            world.remove(ball)

    def test_moving_things_push(self):
        world = World()
        world.gravity = 0
        ball = world.add(Body.ball((0.6, 0, 0), 0.25))
        frame = Frame()
        frame.shapes(Light.day()).block((0, 0, 0), (1, 1, 1))
        world.set_moving(frame)
        self.assertFalse(world.is_free(ball))
        world.step(1 / 60)
        self.assertGreater(ball.pos[0], 0.7)

    def test_balls_swim(self):
        b = Shapes(Light.day())
        b.block((0, -0.5, 0), (4, 1, 4))
        for x, z, w, d in [(1.1, 0, 0.2, 2.4), (-1.1, 0, 0.2, 2.4), (0, 1.1, 2.4, 0.2), (0, -1.1, 2.4, 0.2)]:
            b.block((x, 1, z), (w, 2, d))
        world = World(Level(b))
        water = Liquid.water(world, (-1, 0, -1), (1, 3, 1), 0.2)
        water.fill((-1, 0, -1), (1, 1, 1))
        ball = world.add(Body.ball((0, 1.6, 0), 0.25))
        ball.weight = 10
        for _ in range(180):
            world.step(1 / 60)
            water.step(1 / 60, world)
        self.assertGreater(len(water.drops), 100)
        self.assertGreater(ball.foot[1], 0.2)
        self.assertGreater(water.height(0.6, 0.6), 0.4)
        self.assertIsNone(water.height(9, 9))
        frame = Frame()
        frame.look(Camera((0, 2, 4), (0, 0, 0)), (480, 270))
        water.draw(frame, Light.day())
        self.assertGreater(frame.triangles, 100)

    def test_matrices(self):
        m = Mat4.translation((1, 2, 3)) @ Mat4.scale([2, 2, 2])
        self.assertEqual(m.point((1, 1, 1)), (3, 4, 5))
        self.assertEqual(Mat4(m.values).point((0, 0, 0)), (1, 2, 3))

    def test_values_are_whole(self):
        ball = Body.ball((0, 0, 0), 0.5)
        ball.speed = [1, 2, 3]
        self.assertEqual(ball.speed, (1, 2, 3))
        camera = Camera((0, 0, 0), (1, 0, 0))
        camera.lens = 0.5
        self.assertEqual((camera.lens, camera.ahead), (0.5, (1, 0, 0)))


class Mistakes(unittest.TestCase):
    def test_are_explained(self):
        frame, m = Frame(), Mat4()
        shapes = frame.shapes(Light.day())
        with self.assertRaisesRegex(ValueError, "expected 3 numbers, not 2"):
            shapes.block((0, 0), (1, 1, 1))
        with self.assertRaisesRegex(TypeError, "iterable"):
            shapes.block(1, (1, 1, 1))
        with self.assertRaisesRegex(ValueError, "3 points"):
            shapes.face(m, [(0, 0, 0), (1, 0, 0)])
        with self.assertRaisesRegex(ValueError, "frame.shapes"):
            Level(shapes)
        with self.assertRaisesRegex(ValueError, "do not have 3 bytes"):
            texture.from_rgba(1, 1, b"abc")
        with self.assertRaisesRegex(ValueError, "drop"):
            Liquid.water(World(), (0, 0, 0), (1, 1, 1), 0)
        with self.assertRaisesRegex(ValueError, "make it with hotn.texture|Make it with hotn.texture"):
            Gfx(64, 64).load_textures([b"short"])
        with self.assertRaises(ValueError):
            Gfx(0, 10)

    def test_painting_can_fail(self):
        def broken(x, y):
            raise KeyError("mine")
        with self.assertRaisesRegex(KeyError, "mine"):
            texture.paint(broken)
        self.assertEqual(texture.paint(lambda x, y: (x, y, 0))[:8], bytes([0, 0, 0, 255, 1, 0, 0, 255]))

    def test_modules(self):
        from hotn.texture import plain  # type: ignore[import-not-found]
        self.assertEqual(plain((1, 2, 3))[:4], bytes([1, 2, 3, 255]))
        self.assertEqual(len(hotn.__version__.split(".")), 3)


if __name__ == "__main__":
    unittest.main()
