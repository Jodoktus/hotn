"""Hack old things new: a small 3D renderer that looks like an old console.

Metres, seconds and radians. Y points up. A point, direction or colour is any three numbers, such as `(1, 2, 3)`.
"""
from collections.abc import Callable, Iterable, Sequence
from os import PathLike
from pathlib import Path
from typing import Any, Optional, TypeVar, final

_Vec2 = Iterable[float]
_Vec3 = Iterable[float]
_Color = Iterable[float]
_S = TypeVar("_S")

WHITE: int
"""Plain white texture."""
HALO: int
"""Texture with a round, soft glow."""
EMISSIVE: int
"""Add it to a texture: shines by itself, and ignores lights and shadows."""
MIRROR: int
"""Add it to a texture: reflects where it lies on the plane of `Frame.set_mirror`."""
SKY: int
"""Add it to a texture: far away, without fog and shadow, and not solid."""
SOFT: int
"""Add it to a texture: alpha is blended."""
TEX_SIZE: int
"""Width and height of a texture."""
MAX_LIGHTS: int
"""How many lights a frame has room for."""
__version__: str

class texture:
    """Makes textures for `Gfx.load_textures`. Each is RGBA, `TEX_SIZE` pixels wide and high."""

    @staticmethod
    def plain(color: Sequence[int]) -> bytes:
        """One colour all over, from 0 to 255."""
    @staticmethod
    def checker(a: Sequence[int], b: Sequence[int], squares: int) -> bytes:
        """A chessboard. `squares` is how many there are next to each other, best 2, 4, 8 or 16."""
    @staticmethod
    def paint(color: Callable[[int, int], Iterable[int]]) -> bytes:
        """Asks `color(x, y)` for red, green, blue and maybe alpha of each pixel."""
    @staticmethod
    def from_rgba(width: int, height: int, pixels: bytes) -> bytes:
        """A picture of any size, for example `from_rgba(*image.size, image.convert("RGBA").tobytes())` with Pillow."""

def run(
    title: str,
    start: Optional[Callable[[Gfx], _S]],
    draw: Callable[[_S, Context], Any],
    size: tuple[int, int] = (1280, 720),
    vsync: bool = True,
) -> None:
    """Opens a window and stays until it is closed. Works once in each program, and only in the main thread.

    `start(gfx)` runs once, to load textures and a level. What it returns comes back in every call of
    `draw(state, cx)`, which fills `cx.frame`. That frame is empty each time.
    """

@final
class Context:
    """What you get for every frame."""

    @property
    def gfx(self) -> Gfx: ...
    @property
    def frame(self) -> Frame: ...
    @property
    def input(self) -> Input: ...
    @property
    def time(self) -> float:
        """Seconds since the first frame."""
    @property
    def seconds(self) -> float:
        """Seconds since the last frame, at most 0.1. Multiply speeds by it."""
    @property
    def size(self) -> tuple[float, float]:
        """Width and height of the small picture, in pixels."""
    def look(self, camera: Camera) -> None:
        """Takes this frame from `camera`. Call it before glows, beams and liquids."""
    def ui(self) -> Ui:
        """For text and boxes in front of everything."""
    def quit(self) -> None:
        """Closes the window after this frame."""

@final
class Input:
    """Keys and mouse. Keys have names such as "w", "7", "space", "up", "shift", "ctrl", "escape", "f1"."""

    def down(self, key: str) -> bool:
        """Whether the key is down."""
    def pressed(self, key: str) -> bool:
        """Whether the key went down since the last frame."""
    @property
    def wasd(self) -> tuple[float, float]:
        """Where WASD and the arrow keys want to go: to the right, and ahead. Never longer than 1."""
    @property
    def mouse(self) -> tuple[float, float]:
        """In pixels of the small picture."""
    @property
    def mouse_moved(self) -> tuple[float, float]:
        """How far it went since the last frame."""
    @property
    def wheel(self) -> float:
        """How far it turned since the last frame, in lines. Away from you is above 0."""
    @property
    def mouse_down(self) -> bool: ...
    @property
    def clicked(self) -> bool:
        """Whether the left button went down since the last frame."""
    @property
    def right_down(self) -> bool: ...
    @property
    def right_clicked(self) -> bool: ...
    @property
    def dropped(self) -> list[Path]:
        """Files that were dropped onto the window since the last frame. Always empty on Linux with Wayland."""

@final
class Gfx:
    """The renderer. `Gfx(1280, 720)` draws into memory, without a window."""

    def __new__(cls, width: int, height: int) -> Gfx: ...
    @property
    def size(self) -> tuple[float, float]:
        """Width and height of the small picture, for `Frame.look` and `Frame.overlay`."""
    @property
    def gpu_name(self) -> str: ...
    def load_textures(self, textures: Sequence[bytes]) -> int:
        """Loads textures from `hotn.texture`, and returns the number of the first. Replaces those from before."""
    def add_filter(self, code: str) -> int:
        """Adds a filter of your own for `Frame.set_filter`. It is WGSL code with a function
        `fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32>`. Mistakes in it are a `ValueError`."""
    def set_level(self, level: Level) -> None:
        """Replaces everything that stands still. Draw it with `Frame.draw_level`."""
    def picture(self, frame: Frame) -> bytes:
        """Draws the frame and returns it as RGBA, row by row from the top. Not for windows."""
    def save(self, frame: Frame, path: str | PathLike[str]) -> None:
        """Draws the frame into a PNG file. Not for windows."""

@final
class Frame:
    """Everything in one picture. Call `look` first, then add what you like."""

    def __new__(cls) -> Frame: ...
    def look(self, camera: Camera, size: tuple[float, float]) -> None:
        """`size` is `Gfx.size`. In a window, `Context.look` is shorter."""
    def shapes(self, light: Light) -> Shapes:
        """For boxes and other shapes that move. What stands still is faster in a `Level`."""
    def overlay(self, size: tuple[float, float]) -> Ui:
        """For text and boxes in front. In a window, `Context.ui` is shorter."""
    def draw_level(self) -> None:
        """Draws the level that `Gfx.set_level` got."""
    def glow(self, at: _Vec3, size: float, color: _Vec3) -> None:
        """A round, soft glow."""
    def sprite(self, at: _Vec3, size: float, color: _Color, tex: int = ..., spin: float = 0.0) -> None:
        """A square that faces the camera. Without a texture it is a puff of smoke. The last number of `color` is alpha."""
    def beam(self, start: _Vec3, end: _Vec3, width: float, color: _Vec3) -> None:
        """A glowing line."""
    def lamp(self, at: _Vec3, radius: float, color: _Vec3) -> bool:
        """A light that you can see. False if there are `MAX_LIGHTS` already."""
    def spotlight(self, at: _Vec3, to: _Vec3, angle: float, color: _Vec3) -> bool:
        """A spotlight with a visible beam. `angle` is from its middle to its edge."""
    def add_light(self, at: _Vec3, radius: float, color: _Vec3) -> bool:
        """A light without a glow."""
    def add_spot(self, at: _Vec3, dir: _Vec3, radius: float, angle: float, color: _Vec3) -> bool:
        """A spotlight without a visible beam."""
    def set_time(self, seconds: float) -> None:
        """Moves water and noise on. `run` does it for you."""
    def set_fog(self, color: _Vec3, start: float, end: float) -> None:
        """Fog, which is also the background. Starts and ends this many metres away."""
    def set_snow(self, amount: float) -> None:
        """How much snow lies on the level, from 0 to 1."""
    def set_sun(self, dir: _Vec3, center: _Vec3, radius: float, dark: float) -> None:
        """Shadows within `radius` metres of `center`. `dir` points towards the sun, `dark` goes from 0 to 1."""
    def set_mirror(self, point: _Vec3, normal: _Vec3, strength: float) -> None:
        """Lets surfaces with `MIRROR` reflect where they lie on this plane."""
    def set_puddles(self, coverage: float, ripple: float) -> None:
        """Breaks the mirror into puddles."""
    def set_shading(self, facing: float, highlight: float, sharpness: float) -> None:
        """Makes lights care about the shape of things. Try 1, 0.8, 30."""
    def set_bloom(self, strength: float, start: float = 0.7) -> None:
        """Lets bright parts glow. `start` is how bright they have to be, from 0 to 1."""
    def set_scanlines(self, strength: float) -> None: ...
    def set_color_split(self, strength: float) -> None: ...
    def set_tearing(self, strength: float) -> None: ...
    def set_blocks(self, size: float) -> None:
        """Makes the pixels this many times larger."""
    def set_noise(self, strength: float) -> None: ...
    def set_roll(self, heights: float) -> None:
        """Lets the picture run through upwards."""
    def set_red_edges(self, strength: float) -> None: ...
    def set_fade(self, amount: float) -> None:
        """Fades to black."""
    def set_tint(self, color: _Vec3, amount: float) -> None: ...
    def set_filter(self, filter: str | int, strength: float = 1, size: float = 0, values: Iterable[float] = (0, 0, 0, 0)) -> None:
        """Turns the picture into something else: "ascii", "dots", "handheld", "tube", "blueprint", "pencil", "heat", or
        what `Gfx.add_filter` returned. With `size` at 0 it has its normal size. `values` are for filters of your own."""
    def set_brightness(self, brightness: float) -> None:
        """1 is normal."""
    def clear(self) -> None:
        """Empties everything. `run` does it for you."""
    @property
    def triangles(self) -> int:
        """How many there are, without the level."""

@final
class Shapes:
    """Builds shapes, into a frame with `Frame.shapes(light)`, or for a `Level` with `Shapes(light)`.

    `tint` multiplies the texture, but not under lamps. Where lamps shine, use `hotn.texture.plain`.
    """

    flags: int
    """Flags for everything that follows, such as `EMISSIVE`."""
    density: float
    """Texture repeats per metre."""
    light: Light
    def __new__(cls, light: Light) -> Shapes: ...
    def block(self, center: _Vec3, size: _Vec3, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A box that stands straight."""
    def cube(self, m: Mat4, center: _Vec3, size: _Vec3, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A box, moved and turned by `m`."""
    def taper(self, m: Mat4, center: _Vec3, size: _Vec3, end: _Vec2, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A box whose far (-Z) end is scaled by `end`."""
    def sphere(self, m: Mat4, radius: float, tex: int = ..., tint: Optional[_Vec3] = None) -> None: ...
    def ball(self, body: Body, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """The ball that `body` is, turned as it rolled."""
    def model(self, m: Mat4, model: Model, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A model from a file, moved and turned by `m`."""
    def turned(self, m: Mat4, center: _Vec2, profile: Sequence[tuple[float, float]], sides: int, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A shape turned around the Z axis. `profile` lists (z, radius) from front (-Z) to back."""
    def face(self, m: Mat4, points: Sequence[_Vec3], uvs: Optional[Sequence[_Vec2]] = None, tex: int = ..., tint: Optional[_Vec3] = None) -> None:
        """A flat shape. The points go counter-clockwise as seen from the front."""

@final
class Model:
    """A shape from an STL file, made ready for the engine: with Y up, on the ground, and with as few triangles as
    the shape needs. Draw it with `Shapes.model`."""

    def __new__(cls, stl: bytes) -> Model:
        """Takes what is in an STL file. One unit there is one metre here, so call `fit` next."""
    @staticmethod
    def open(path: str | PathLike[str]) -> Model: ...
    def fit(self, longest: float) -> Model:
        """The same with its longest side this many metres long."""
    def turned(self, axis: _Vec3, angle: float) -> Model:
        """The same turned around `axis`, and back on the ground."""
    def simplify(self, triangles: int) -> Model:
        """The same with about this many triangles, or fewer."""
    def smooth(self, angle: float) -> Model:
        """Edges that bend by more than `angle`, in radians, look sharp. 0 makes every triangle flat."""
    @property
    def size(self) -> tuple[float, float, float]:
        """Width, height and depth in metres."""
    @property
    def triangles(self) -> int: ...
    @property
    def loaded(self) -> int:
        """How many triangles the file had."""
    def to_stl(self) -> bytes:
        """The model as it is now, as an STL file that loads fast."""

@final
class Level:
    """Everything that stands still, from `Shapes(light)`."""

    def __new__(cls, shapes: Shapes) -> Level: ...
    @property
    def triangles(self) -> int: ...

@final
class Ui:
    """Text and boxes, in pixels of the small picture. X goes right and Y goes down from the top left corner."""

    @property
    def w(self) -> float: ...
    @property
    def h(self) -> float: ...
    def quad(self, x: float, y: float, w: float, h: float, tex: int, uv: Iterable[float], color: _Color) -> None:
        """A piece of a texture. `uv` is left, top, right and bottom of the piece, from 0 to 1."""
    def rect(self, x: float, y: float, w: float, h: float, color: _Color) -> None: ...
    def frame(self, x: float, y: float, w: float, h: float, color: _Color) -> None:
        """The outline of a box."""
    def text(self, x: float, y: float, scale: float, color: _Color, text: str) -> None: ...
    def label(self, x: float, y: float, scale: float, color: _Color, text: str) -> None:
        """Text with a dark edge."""
    def center(self, y: float, scale: float, color: _Color, text: str) -> None:
        """A label in the middle of the picture."""
    def neon(self, x: float, y: float, scale: float, color: _Vec3, level: float, text: str) -> None: ...
    @staticmethod
    def text_width(text: str, scale: float) -> float: ...

@final
class Mat4:
    """Moves and turns things. `a @ b` does `b` first."""

    def __new__(cls, values: Optional[Iterable[float]] = None) -> Mat4:
        """Changes nothing, or takes 16 numbers, column by column."""
    @staticmethod
    def translation(by: _Vec3) -> Mat4: ...
    @staticmethod
    def rotation_x(angle: float) -> Mat4: ...
    @staticmethod
    def rotation_y(angle: float) -> Mat4: ...
    @staticmethod
    def rotation_z(angle: float) -> Mat4: ...
    @staticmethod
    def rotation(axis: _Vec3, angle: float) -> Mat4: ...
    @staticmethod
    def scale(by: _Vec3) -> Mat4: ...
    def point(self, p: _Vec3) -> tuple[float, float, float]:
        """Where the point goes."""
    @property
    def values(self) -> list[float]: ...
    def __matmul__(self, other: Mat4, /) -> Mat4: ...

@final
class Camera:
    """Where the picture is taken from."""

    eye: tuple[float, float, float]
    ahead: tuple[float, float, float]
    roll: float
    lens: float
    """The angle it sees from top to bottom. 1.0 is usual."""
    def __new__(cls, eye: _Vec3, target: _Vec3) -> Camera: ...
    @staticmethod
    def turned(eye: _Vec3, yaw: float, pitch: float) -> Camera:
        """For a camera that a mouse turns. With `yaw` at 0 it looks along -Z, and more turns it to the right."""
    @property
    def right(self) -> tuple[float, float, float]: ...
    @property
    def up(self) -> tuple[float, float, float]: ...

@final
class Light:
    """The light that goes into the colours of shapes. Lamps come on top."""

    def __new__(cls, ambient: _Vec3, dir: _Vec3, color: _Vec3) -> Light: ...
    @staticmethod
    def day() -> Light: ...
    @staticmethod
    def night() -> Light: ...
    @property
    def ambient(self) -> tuple[float, float, float]: ...
    @property
    def dir(self) -> tuple[float, float, float]: ...
    @property
    def color(self) -> tuple[float, float, float]: ...

@final
class Body:
    """A ball, or a player. Set whole values: `body.speed = (0, 3, 0)`."""

    pos: tuple[float, float, float]
    """The middle."""
    speed: tuple[float, float, float]
    """Metres per second."""
    turn: tuple[float, float, float, float]
    radius: float
    height: float
    weight: float
    bounce: float
    grip: float
    gravity: float
    climb: float
    fixed: bool
    grounded: bool
    """Whether it stood on something in the last step."""
    @staticmethod
    def ball(pos: _Vec3, radius: float) -> Body: ...
    @staticmethod
    def player(foot: _Vec3) -> Body: ...
    def walk(self, speed: _Vec3) -> None:
        """Goes this way until the next call. Call it in every frame."""
    def jump(self, height: float) -> bool:
        """Only from the ground: False if there is none."""
    @property
    def eye(self) -> tuple[float, float, float]: ...
    @property
    def foot(self) -> tuple[float, float, float]: ...
    @property
    def matrix(self) -> Mat4:
        """Moves shapes to where the body is."""

@final
class World:
    """Everything that can touch. The level never moves, and bodies move by themselves."""

    gravity: float
    def __new__(cls, level: Optional[Level] = None) -> World: ...
    def add(self, body: Body) -> Body:
        """Adds a body and returns it."""
    def remove(self, body: Body) -> None: ...
    @property
    def bodies(self) -> tuple[Body, ...]: ...
    def set_moving(self, frame: Frame) -> None:
        """Lets the shapes that are in `frame` now push bodies aside."""
    def is_free(self, body: Body) -> bool:
        """Whether a body has room where it is."""
    def step(self, seconds: float) -> None: ...

@final
class Liquid:
    """Water, slime, lava or something of your own, between two corners of a `World`."""

    color: tuple[float, float, float]
    cloudy: float
    foam: float
    thick: float
    glows: bool
    weight: float
    gravity: float
    limit: int
    """There are never more drops than this."""
    @staticmethod
    def water(world: World, min: _Vec3, max: _Vec3, drop: float) -> Liquid:
        """`drop` is the size of a drop in metres."""
    @staticmethod
    def slime(world: World, min: _Vec3, max: _Vec3, drop: float) -> Liquid: ...
    @staticmethod
    def lava(world: World, min: _Vec3, max: _Vec3, drop: float) -> Liquid: ...
    def fill(self, min: _Vec3, max: _Vec3) -> None: ...
    def pour(self, start: _Vec3, radius: float, speed: _Vec3, seconds: float) -> None:
        """Lets it run out of a round opening. Call it in every frame, with the seconds of the frame."""
    def clear(self) -> None: ...
    @property
    def drops(self) -> list[tuple[float, float, float]]: ...
    def height(self, x: float, z: float) -> Optional[float]:
        """How high it stands at this place, or None."""
    def splash(self, at: _Vec3, radius: float, speed: float) -> None: ...
    def step(self, seconds: float, world: Optional[World] = None) -> None:
        """Moves it on. The bodies of `world` push it aside, and it carries them."""
    def draw(self, frame: Frame, light: Light) -> None:
        """Call `look` before."""
