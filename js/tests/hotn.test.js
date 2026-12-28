// Everything but drawing, which needs a browser. Run it with `node --test js/tests/hotn.test.js` after `js/build.sh`.
// Set HOTN to the folder if it is not target/js.
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { resolve } from "node:path";
import test from "node:test";
import { pathToFileURL } from "node:url";

const folder = pathToFileURL(resolve(process.env.HOTN ?? "target/js") + "/");
const hotn = await import(new URL("hotn.js", folder));
await hotn.default({ module_or_path: await readFile(new URL("hotn_bg.wasm", folder)) });
const { Body, Camera, Frame, Level, Light, Liquid, Mat4, Mixer, Shapes, Sound, Texture, Tune, World } = hotn;

const near = (a, b, by = 0.01) => assert.ok(Math.abs(a - b) < by, `${a} is not near ${b}`);

function room(size) {
  const b = new Shapes(Light.day()), h = size / 2 + 0.1;
  b.block([0, -0.5, 0], [size + 1, 1, size + 1]);
  for (const [x, z, w, d] of [[h, 0, 0.2, size + 0.4], [-h, 0, 0.2, size + 0.4], [0, h, size + 0.4, 0.2], [0, -h, size + 0.4, 0.2]]) {
    b.block([x, 1, z], [w, 2, d]);
  }
  return new Level(b);
}

test("a player lands, walks and jumps", () => {
  const world = new World(room(10)), me = world.add(Body.player([0, 1, 0]));
  assert.equal(me.jump(1), false);
  for (let i = 0; i < 120; i++) world.step(1 / 60);
  assert.ok(me.grounded);
  near(me.foot[1], 0);
  me.walk([0, 0, -4]);
  assert.ok(me.jump(1));
  world.step(1 / 60);
  assert.ok(me.pos[2] < 0 && me.foot[1] > 0);
});

test("the world shares its bodies", () => {
  const world = World.empty(), ball = Body.ball([0, 0, 0], 0.5), same = world.add(ball);
  ball.speed = [1, 0, 0];
  world.gravity = 0;
  world.step(0.1);
  near(same.pos[0], 0.1, 0.02);
  assert.equal(world.bodies.length, 1);
  assert.throws(() => world.add(same), /already/);
  world.remove(same);
  assert.throws(() => world.remove(ball), /not in the world/);
});

test("moving things push", () => {
  const world = World.empty(), frame = new Frame();
  world.gravity = 0;
  const ball = world.add(Body.ball([0.6, 0, 0], 0.25));
  frame.shapes(Light.day()).block([0, 0, 0], [1, 1, 1]);
  assert.equal(frame.triangles, 12);
  world.setMoving(frame);
  assert.equal(world.isFree(ball), false);
  world.step(1 / 60);
  assert.ok(ball.pos[0] > 0.7);
});

test("balls swim", () => {
  const world = new World(room(2)), water = Liquid.water(world, [-1, 0, -1], [1, 3, 1], 0.2);
  water.fill([-1, 0, -1], [1, 1, 1]);
  const ball = world.add(Body.ball([0, 1.6, 0], 0.25));
  ball.weight = 10;
  for (let i = 0; i < 180; i++) {
    world.step(1 / 60);
    water.step(1 / 60, world);
  }
  assert.ok(water.count > 100);
  assert.equal(water.drops.length, water.count * 3);
  assert.ok(ball.foot[1] > 0.2);
  assert.ok(water.height(0.6, 0.6) > 0.4);
  assert.equal(water.height(9, 9), undefined);
  const frame = new Frame();
  frame.look(new Camera([0, 2, 4], [0, 0, 0]), [480, 270]);
  water.draw(frame, Light.day());
  assert.ok(frame.triangles > 100);
});

test("matrices", () => {
  const m = Mat4.mul(Mat4.translation([1, 2, 3]), Mat4.scale([2, 2, 2]));
  assert.deepEqual([...Mat4.point(m, [1, 1, 1])], [3, 4, 5]);
  assert.deepEqual([...Mat4.point([...m], [0, 0, 0])], [1, 2, 3]);
});

test("textures", () => {
  assert.deepEqual([...Texture.plain([1, 2, 3]).slice(0, 4)], [1, 2, 3, 255]);
  assert.deepEqual([...Texture.paint((x, y) => [x, y, 0]).slice(0, 8)], [0, 0, 0, 255, 1, 0, 0, 255]);
  assert.equal(Texture.checker([0, 0, 0], [9, 9, 9], 8).length, Texture.SIZE ** 2 * 4);
  assert.equal(Texture.WHITE, 0);
  assert.throws(() => Texture.paint(() => { throw new RangeError("mine"); }), RangeError);
});

test("mistakes are explained", () => {
  const shapes = new Frame().shapes(Light.day());
  assert.throws(() => shapes.block([0, 0], [1, 1, 1]), /expected 3 numbers, not 2/);
  assert.throws(() => shapes.face(Mat4.identity(), [[0, 0, 0], [1, 0, 0]]), /3 points/);
  shapes.face(Mat4.identity(), [[0, 0, 0], [1, 0, 0], [0, 1, 0]]);
  assert.throws(() => new Level(shapes), /frame.shapes/);
  assert.throws(() => Texture.fromRgba(1, 1, [1, 2, 3]), /do not have 3 bytes/);
  assert.throws(() => Liquid.water(World.empty(), [0, 0, 0], [1, 1, 1], 0), /drop/);
  assert.throws(() => hotn.run(null, () => {}), /web page/);
  assert.throws(() => hotn.run(null, 5), /function/);
});

test("filters have names", () => {
  const frame = new Frame();
  frame.setFilter("ascii");
  frame.setFilter("dots", 0.5, 4);
  frame.setFilter(0, 1, 0, [1, 2, 3, 4]);
  assert.throws(() => frame.setFilter("letters"), /no filter.*ascii/);
  assert.throws(() => frame.setFilter({}), /addFilter/);
  assert.throws(() => frame.setFilter("ascii", 1, 0, [1]), /4/);
});

test("sounds are mixed", () => {
  const mixer = Mixer.offscreen(), flat = Sound.fromSamples(new Array(4800).fill(0.5), 1, 48000);
  const voice = mixer.play(flat, { volume: 0.5 });
  mixer.change(voice, { volume: 1 });
  assert.ok(mixer.isPlaying(voice));
  mixer.update(0.2);
  assert.ok(!mixer.isPlaying(voice));
  const heard = mixer.recording(), { samples } = heard;
  assert.deepEqual([heard.channels, heard.rate, samples[4000], samples.at(-1)], [2, 48000, 0.5, 0]);
  near(heard.seconds, 0.2, 0.001);
  // From the right.
  mixer.listen(new Camera([0, 0, 0], [0, 0, -1]));
  mixer.playAt(flat, [2, 0, 0]);
  mixer.update(0.05);
  const [left, right] = mixer.recording().samples.slice(-2);
  assert.ok(left < right * 0.7);
  assert.equal(mixer.problem, undefined);
});

test("sounds from numbers, letters and files", () => {
  const beep = Sound.synth({ wave: "saw", pitch: 900, slide: -3, fade: 0.4 });
  near(beep.seconds, 0.4);
  assert.ok(Sound.coin().plus(beep, 1).seconds > 1.3);
  assert.equal(Sound.fromWav(beep.toWav()).samples.length, beep.samples.length);
  const tune = new Tune(120).part("triangle", "c4 e g+b -").part({ wave: "noise", volume: 0.2 }, "k h");
  assert.equal(tune.sound().seconds, 1);
  assert.throws(() => Sound.synth({ wave: "sinus" }), /triangle/);
  assert.throws(() => Sound.synth({ pich: 3 }), /no option.*pich/);
  assert.throws(() => Sound.synth({ pitch: "high" }), /number/);
  assert.throws(() => tune.part("sine", "c4 x"), /step 2/);
  assert.throws(() => Sound.fromWav(new Uint8Array(3)), /WAV/);
  assert.throws(() => Mixer.offscreen().play(beep, { place: [1, 2] }), /3 numbers/);
});

test("without a web page, sounds still end", () => {
  const mixer = new Mixer(), voice = mixer.play(Sound.click());
  assert.match(mixer.problem, /web page/);
  mixer.update(1);
  assert.ok(!mixer.isPlaying(voice));
});
