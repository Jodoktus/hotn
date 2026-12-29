//! hotn for Python. Names and order are those of the Rust engine, so its guide holds here, too.
//!
//! The engine hands out things that borrow from a frame, which Python cannot do. So a `Shapes` or `Ui` here keeps
//! the frame it draws into, and `World` copies its bodies in and out around each step.
use engine::app::{key_named, App};
use engine::filter::{self, Filter};
use engine::gfx::TEX_SIZE;
use engine::glam::{Mat4 as M4, Quat, Vec2, Vec3, Vec4};
use engine::{app, camera, collide, font, gfx, liquid, mesh, texture};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyTuple};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type T3 = (f32, f32, f32);

/// This many numbers, from a tuple, a list, a numpy array or anything else that can be gone through.
struct Numbers<const N: usize>([f32; N]);

impl<'a, 'py, const N: usize> FromPyObject<'a, 'py> for Numbers<N> {
    type Error = PyErr;

    fn extract(ob: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let all: Vec<f32> = ob.try_iter()?.map(|v| v?.extract()).collect::<PyResult<_>>()?;
        let n = all.len();
        all.try_into().map(Numbers).map_err(|_| PyValueError::new_err(format!("expected {N} numbers, not {n}")))
    }
}

/// A filter by its name, or one that `Gfx.add_filter` returned.
#[derive(FromPyObject)]
enum Which {
    Named(String),
    Own(u32),
}

type V2 = Numbers<2>;
type V3 = Numbers<3>;

impl V2 {
    fn v(self) -> Vec2 {
        self.0.into()
    }
}

impl V3 {
    fn v(self) -> Vec3 {
        self.0.into()
    }
}

/// Red, green and blue, with or without alpha.
struct Color([f32; 4]);

impl<'a, 'py> FromPyObject<'a, 'py> for Color {
    type Error = PyErr;

    fn extract(ob: Borrowed<'a, 'py, PyAny>) -> PyResult<Self> {
        let all: Vec<f32> = ob.try_iter()?.map(|v| v?.extract()).collect::<PyResult<_>>()?;
        match all[..] {
            [r, g, b] => Ok(Color([r, g, b, 1.0])),
            [r, g, b, a] => Ok(Color([r, g, b, a])),
            _ => Err(PyValueError::new_err(format!("a colour has 3 or 4 numbers, not {}", all.len()))),
        }
    }
}

fn tint(t: Option<V3>) -> Vec3 {
    t.map_or(Vec3::ONE, V3::v)
}

fn wrong(e: String) -> PyErr {
    PyRuntimeError::new_err(e)
}

/// A 4x4 matrix that moves and turns things. `a @ b` does `b` first.
#[pyclass(frozen, from_py_object, module = "hotn")]
#[derive(Clone, Copy)]
struct Mat4(M4);

#[pymethods]
impl Mat4 {
    /// The matrix that changes nothing, or one from 16 numbers, column by column.
    #[new]
    #[pyo3(signature = (values=None))]
    fn new(values: Option<Numbers<16>>) -> Mat4 {
        Mat4(values.map_or(M4::IDENTITY, |v| M4::from_cols_array(&v.0)))
    }

    #[staticmethod]
    fn translation(by: V3) -> Mat4 {
        Mat4(M4::from_translation(by.v()))
    }

    #[staticmethod]
    fn rotation_x(angle: f32) -> Mat4 {
        Mat4(M4::from_rotation_x(angle))
    }

    #[staticmethod]
    fn rotation_y(angle: f32) -> Mat4 {
        Mat4(M4::from_rotation_y(angle))
    }

    #[staticmethod]
    fn rotation_z(angle: f32) -> Mat4 {
        Mat4(M4::from_rotation_z(angle))
    }

    #[staticmethod]
    fn rotation(axis: V3, angle: f32) -> Mat4 {
        Mat4(M4::from_axis_angle(axis.v().normalize_or(Vec3::Y), angle))
    }

    #[staticmethod]
    fn scale(by: V3) -> Mat4 {
        Mat4(M4::from_scale(by.v()))
    }

    fn point(&self, p: V3) -> T3 {
        self.0.transform_point3(p.v()).into()
    }

    #[getter]
    fn values(&self) -> [f32; 16] {
        self.0.to_cols_array()
    }

    fn __matmul__(&self, other: &Mat4) -> Mat4 {
        Mat4(self.0 * other.0)
    }

    fn __repr__(&self) -> String {
        format!("Mat4({:?})", self.0.to_cols_array())
    }
}

/// Where the picture is taken from.
#[pyclass(from_py_object, module = "hotn")]
#[derive(Clone, Copy)]
struct Camera(camera::Camera);

#[pymethods]
impl Camera {
    /// Looks from `eye` at `target`.
    #[new]
    fn new(eye: V3, target: V3) -> Camera {
        Camera(camera::Camera::new(eye.v(), target.v()))
    }

    #[staticmethod]
    fn turned(eye: V3, yaw: f32, pitch: f32) -> Camera {
        Camera(camera::Camera::turned(eye.v(), yaw, pitch))
    }

    #[getter]
    fn eye(&self) -> T3 {
        self.0.eye.into()
    }

    #[setter]
    fn set_eye(&mut self, v: V3) {
        self.0.eye = v.v();
    }

    #[getter]
    fn ahead(&self) -> T3 {
        self.0.ahead.into()
    }

    #[setter]
    fn set_ahead(&mut self, v: V3) {
        self.0.ahead = v.v();
    }

    #[getter]
    fn roll(&self) -> f32 {
        self.0.roll
    }

    #[setter]
    fn set_roll(&mut self, v: f32) {
        self.0.roll = v;
    }

    #[getter]
    fn lens(&self) -> f32 {
        self.0.lens
    }

    #[setter]
    fn set_lens(&mut self, v: f32) {
        self.0.lens = v;
    }

    #[getter]
    fn right(&self) -> T3 {
        self.0.right().into()
    }

    #[getter]
    fn up(&self) -> T3 {
        self.0.up().into()
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// The light that goes into the colours of shapes. Lamps come on top.
#[pyclass(from_py_object, module = "hotn")]
#[derive(Clone, Copy)]
struct Light(mesh::Light);

#[pymethods]
impl Light {
    /// `dir` points towards the sun.
    #[new]
    fn new(ambient: V3, dir: V3, color: V3) -> Light {
        Light(mesh::Light { ambient: ambient.v(), dir: dir.v().normalize_or(Vec3::Y), color: color.v() })
    }

    #[staticmethod]
    fn day() -> Light {
        Light(mesh::Light::day())
    }

    #[staticmethod]
    fn night() -> Light {
        Light(mesh::Light::night())
    }

    #[getter]
    fn ambient(&self) -> T3 {
        self.0.ambient.into()
    }

    #[getter]
    fn dir(&self) -> T3 {
        self.0.dir.into()
    }

    #[getter]
    fn color(&self) -> T3 {
        self.0.color.into()
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// Where shapes go: into a frame, or a list of their own that becomes a level.
enum Place {
    Frame(Py<Frame>),
    Own(Vec<gfx::Vertex>),
}

/// Builds shapes. Get one from `Frame.shapes`, or make one to build a `Level`.
#[pyclass(module = "hotn")]
struct Shapes {
    place: Place,
    light: mesh::Light,
    /// Flags for everything that follows, such as `EMISSIVE`.
    #[pyo3(get, set)]
    flags: u32,
    /// Texture repeats per metre.
    #[pyo3(get, set)]
    density: f32,
}

impl Shapes {
    fn build(&mut self, py: Python, work: impl FnOnce(&mut mesh::Builder)) {
        let mut frame;
        let out = match &mut self.place {
            Place::Own(list) => list,
            Place::Frame(f) => {
                frame = f.borrow_mut(py);
                &mut frame.0.solid
            }
        };
        work(&mut mesh::Builder { out, flags: self.flags, light: self.light, density: self.density });
    }
}

#[pymethods]
impl Shapes {
    #[new]
    fn new(light: Light) -> Shapes {
        Shapes { place: Place::Own(vec![]), light: light.0, flags: 0, density: 0.5 }
    }

    /// The light that falls on what follows.
    #[getter]
    fn light(&self) -> Light {
        Light(self.light)
    }

    #[setter]
    fn set_light(&mut self, light: Light) {
        self.light = light.0;
    }

    #[pyo3(signature = (center, size, tex=font::WHITE, tint=None))]
    fn block(&mut self, py: Python, center: V3, size: V3, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.block(center.v(), size.v(), tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, center, size, tex=font::WHITE, tint=None))]
    fn cube(&mut self, py: Python, m: Mat4, center: V3, size: V3, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.cube(&m.0, center.v(), size.v(), tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, center, size, end, tex=font::WHITE, tint=None))]
    #[allow(clippy::too_many_arguments)]
    fn taper(&mut self, py: Python, m: Mat4, center: V3, size: V3, end: V2, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.taper(&m.0, center.v(), size.v(), end.v(), tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, radius, tex=font::WHITE, tint=None))]
    fn sphere(&mut self, py: Python, m: Mat4, radius: f32, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.sphere(&m.0, radius, tex, self::tint(tint)));
    }

    #[pyo3(signature = (body, tex=font::WHITE, tint=None))]
    fn ball(&mut self, py: Python, body: &Body, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.ball(&body.0, tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, model, tex=font::WHITE, tint=None))]
    fn model(&mut self, py: Python, m: Mat4, model: &Model, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.model(&m.0, &model.0, tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, center, profile, sides, tex=font::WHITE, tint=None))]
    #[allow(clippy::too_many_arguments)]
    fn turned(&mut self, py: Python, m: Mat4, center: V2, profile: Vec<(f32, f32)>, sides: usize, tex: u32, tint: Option<V3>) {
        self.build(py, |b| b.turned(&m.0, center.v(), &profile, sides, tex, self::tint(tint)));
    }

    #[pyo3(signature = (m, points, uvs=None, tex=font::WHITE, tint=None))]
    fn face(&mut self, py: Python, m: Mat4, points: Vec<V3>, uvs: Option<Vec<V2>>, tex: u32, tint: Option<V3>) -> PyResult<()> {
        let points: Vec<Vec3> = points.into_iter().map(V3::v).collect();
        let uvs = uvs.map_or_else(|| vec![Vec2::splat(0.5); points.len()], |u| u.into_iter().map(V2::v).collect());
        if points.len() < 3 || uvs.len() != points.len() {
            return Err(PyValueError::new_err(format!("a face needs 3 points or more, and as many uvs, not {} and {}", points.len(), uvs.len())));
        }
        self.build(py, |b| b.face(&m.0, &points, &uvs, tex, self::tint(tint)));
        Ok(())
    }
}

/// A shape from an STL file.
#[pyclass(frozen, module = "hotn")]
struct Model(engine::model::Model);

#[pymethods]
impl Model {
    /// Takes what is in an STL file.
    #[new]
    fn new(py: Python, stl: Vec<u8>) -> PyResult<Model> {
        py.detach(|| engine::model::Model::from_stl(&stl)).map(Model).map_err(PyValueError::new_err)
    }

    /// Reads an STL file.
    #[staticmethod]
    fn open(py: Python, path: PathBuf) -> PyResult<Model> {
        let bytes = std::fs::read(&path)?;
        let made = py.detach(|| engine::model::Model::from_stl(&bytes));
        made.map(Model).map_err(|e| PyValueError::new_err(format!("{}: {e}", path.display())))
    }

    fn fit(&self, longest: f32) -> Model {
        Model(self.0.clone().fit(longest))
    }

    fn turned(&self, axis: V3, angle: f32) -> Model {
        Model(self.0.clone().turned(Quat::from_axis_angle(axis.v().normalize_or(Vec3::Y), angle)))
    }

    fn simplify(&self, py: Python, triangles: usize) -> Model {
        py.detach(|| Model(self.0.clone().simplify(triangles)))
    }

    fn smooth(&self, angle: f32) -> Model {
        Model(self.0.clone().smooth(angle))
    }

    #[getter]
    fn size(&self) -> T3 {
        self.0.size().into()
    }

    #[getter]
    fn triangles(&self) -> usize {
        self.0.triangles()
    }

    #[getter]
    fn loaded(&self) -> usize {
        self.0.loaded()
    }

    fn to_stl<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &self.0.to_stl())
    }
}

/// Everything that stands still.
#[pyclass(frozen, module = "hotn")]
struct Level(Arc<mesh::Level>);

#[pymethods]
impl Level {
    /// Everything that is in `shapes` now, which have to be made with `Shapes(light)`.
    #[new]
    fn new(shapes: &Shapes) -> PyResult<Level> {
        match &shapes.place {
            Place::Own(list) => Ok(Level(Arc::new(mesh::Level::from_triangles(list)))),
            Place::Frame(_) => Err(PyValueError::new_err("make the shapes for a level with Shapes(light), not with frame.shapes(light)")),
        }
    }

    #[getter]
    fn triangles(&self) -> usize {
        self.0.indices.len() / 3
    }
}

/// Everything in one picture.
#[pyclass(module = "hotn")]
struct Frame(gfx::Frame);

#[pymethods]
impl Frame {
    #[new]
    fn new() -> Frame {
        Frame(gfx::Frame::default())
    }

    fn look(&mut self, camera: Camera, size: (f32, f32)) {
        self.0.look(&camera.0, size);
    }

    fn shapes(this: Py<Self>, light: Light) -> Shapes {
        Shapes { place: Place::Frame(this), light: light.0, flags: 0, density: 0.5 }
    }

    fn overlay(this: Py<Self>, size: (f32, f32)) -> Ui {
        Ui { frame: this, w: size.0, h: size.1 }
    }

    fn draw_level(&mut self) {
        self.0.draw_level();
    }

    fn glow(&mut self, at: V3, size: f32, color: V3) {
        self.0.glow(at.v(), size, color.v());
    }

    #[pyo3(signature = (at, size, color, tex=font::HALO, spin=0.0))]
    fn sprite(&mut self, at: V3, size: f32, color: Color, tex: u32, spin: f32) {
        self.0.sprite(at.v(), size, spin, tex, Vec4::from(color.0));
    }

    fn beam(&mut self, start: V3, end: V3, width: f32, color: V3) {
        self.0.beam(start.v(), end.v(), width, color.v());
    }

    fn lamp(&mut self, at: V3, radius: f32, color: V3) -> bool {
        self.0.lamp(at.v(), radius, color.v())
    }

    fn spotlight(&mut self, at: V3, to: V3, angle: f32, color: V3) -> bool {
        self.0.spotlight(at.v(), to.v(), angle, color.v())
    }

    fn add_light(&mut self, at: V3, radius: f32, color: V3) -> bool {
        self.0.globals.add_light(at.v(), radius, color.v())
    }

    fn add_spot(&mut self, at: V3, dir: V3, radius: f32, angle: f32, color: V3) -> bool {
        self.0.globals.add_spot(at.v(), dir.v(), radius, angle, color.v())
    }

    fn set_time(&mut self, seconds: f32) {
        self.0.globals.set_time(seconds);
    }

    fn set_fog(&mut self, color: V3, start: f32, end: f32) {
        self.0.globals.set_fog(color.v(), start, end);
    }

    fn set_snow(&mut self, amount: f32) {
        self.0.globals.set_snow(amount);
    }

    fn set_sun(&mut self, dir: V3, center: V3, radius: f32, dark: f32) {
        self.0.globals.set_sun(dir.v(), center.v(), radius, dark);
    }

    fn set_mirror(&mut self, point: V3, normal: V3, strength: f32) {
        self.0.globals.set_mirror(point.v(), normal.v(), strength);
    }

    fn set_puddles(&mut self, coverage: f32, ripple: f32) {
        self.0.globals.set_puddles(coverage, ripple);
    }

    fn set_shading(&mut self, facing: f32, highlight: f32, sharpness: f32) {
        self.0.globals.set_shading(facing, highlight, sharpness);
    }

    #[pyo3(signature = (strength, start=0.7))]
    fn set_bloom(&mut self, strength: f32, start: f32) {
        self.0.globals.set_bloom(strength, start);
    }

    fn set_scanlines(&mut self, strength: f32) {
        self.0.globals.set_scanlines(strength);
    }

    fn set_color_split(&mut self, strength: f32) {
        self.0.globals.set_color_split(strength);
    }

    fn set_tearing(&mut self, strength: f32) {
        self.0.globals.set_tearing(strength);
    }

    fn set_blocks(&mut self, size: f32) {
        self.0.globals.set_blocks(size);
    }

    fn set_noise(&mut self, strength: f32) {
        self.0.globals.set_noise(strength);
    }

    fn set_roll(&mut self, heights: f32) {
        self.0.globals.set_roll(heights);
    }

    fn set_red_edges(&mut self, strength: f32) {
        self.0.globals.set_red_edges(strength);
    }

    fn set_fade(&mut self, amount: f32) {
        self.0.globals.set_fade(amount);
    }

    fn set_tint(&mut self, color: V3, amount: f32) {
        self.0.globals.set_tint(color.v(), amount);
    }

    #[pyo3(signature = (filter, strength=1.0, size=0.0, values=Numbers([0.0; 4])))]
    fn set_filter(&mut self, filter: Which, strength: f32, size: f32, values: Numbers<4>) -> PyResult<()> {
        let filter = match filter {
            Which::Own(n) => Filter::Own(n),
            Which::Named(name) => Filter::named(&name).ok_or_else(|| {
                let names: Vec<_> = Filter::ALL.iter().map(|f| f.name()).collect();
                PyValueError::new_err(format!("there is no filter {name:?}, only none, {}", names.join(", ")))
            })?,
        };
        let g = &mut self.0.globals;
        g.set_filter(filter, strength);
        g.set_filter_size(size);
        g.set_filter_values(values.0);
        Ok(())
    }

    fn set_brightness(&mut self, brightness: f32) {
        self.0.globals.set_brightness(brightness);
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    /// How many triangles are in it, without the level.
    #[getter]
    fn triangles(&self) -> usize {
        let f = &self.0;
        [&f.solid, &f.add, &f.blend, &f.gun, &f.gun_add, &f.ui].iter().map(|l| l.len()).sum::<usize>() / 3
    }
}

/// Draws text and boxes in front of everything, in pixels of the small picture.
#[pyclass(frozen, module = "hotn")]
struct Ui {
    frame: Py<Frame>,
    #[pyo3(get)]
    w: f32,
    #[pyo3(get)]
    h: f32,
}

impl Ui {
    fn with(&self, py: Python, work: impl FnOnce(&mut mesh::Ui)) {
        work(&mut self.frame.borrow_mut(py).0.overlay((self.w, self.h)));
    }
}

#[pymethods]
impl Ui {
    #[allow(clippy::too_many_arguments)]
    fn quad(&self, py: Python, x: f32, y: f32, w: f32, h: f32, tex: u32, uv: Numbers<4>, color: Color) {
        self.with(py, |u| u.quad(x, y, w, h, tex, uv.0, color.0));
    }

    fn rect(&self, py: Python, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.with(py, |u| u.rect(x, y, w, h, color.0));
    }

    fn frame(&self, py: Python, x: f32, y: f32, w: f32, h: f32, color: Color) {
        self.with(py, |u| u.frame(x, y, w, h, color.0));
    }

    fn text(&self, py: Python, x: f32, y: f32, scale: f32, color: Color, text: &str) {
        self.with(py, |u| u.text(x, y, scale, color.0, text));
    }

    fn label(&self, py: Python, x: f32, y: f32, scale: f32, color: Color, text: &str) {
        self.with(py, |u| u.label(x, y, scale, color.0, text));
    }

    fn center(&self, py: Python, y: f32, scale: f32, color: Color, text: &str) {
        self.with(py, |u| u.center(y, scale, color.0, text));
    }

    #[allow(clippy::too_many_arguments)]
    fn neon(&self, py: Python, x: f32, y: f32, scale: f32, color: V3, level: f32, text: &str) {
        self.with(py, |u| u.neon(x, y, scale, color.0, level, text));
    }

    #[staticmethod]
    fn text_width(text: &str, scale: f32) -> f32 {
        mesh::Ui::text_width(text, scale)
    }
}

/// What a window should load once Python is done with the frame.
#[derive(Default)]
struct Waiting {
    textures: Option<Vec<Vec<u8>>>,
    filters: Vec<String>,
    level: Option<Arc<mesh::Level>>,
}

impl Waiting {
    fn load(self, gfx: &mut gfx::Gfx) -> Result<(), String> {
        if let Some(t) = self.textures {
            gfx.load_textures(&t)?;
        }
        for f in &self.filters {
            gfx.add_filter(f)?;
        }
        self.level.map_or(Ok(()), |l| gfx.set_level(&l))
    }
}

enum Renderer {
    Own(Box<gfx::Gfx>),
    /// The window has it, and hands it out only between frames.
    Window(Waiting),
}

/// The renderer. `Gfx(width, height)` draws into memory. `run` makes one for its window.
#[pyclass(unsendable, module = "hotn")]
struct Gfx {
    inner: Renderer,
    size: (f32, f32),
    full: (u32, u32),
    #[pyo3(get)]
    gpu_name: String,
    /// How many filters were added.
    filters: u32,
}

impl Gfx {
    fn draw(&mut self, frame: &mut Frame) -> PyResult<Vec<u8>> {
        match &mut self.inner {
            Renderer::Own(g) => g.picture(&mut frame.0).map_err(wrong),
            Renderer::Window(_) => Err(wrong("a picture can only be returned without a window: use Gfx(width, height)".into())),
        }
    }
}

#[pymethods]
impl Gfx {
    #[new]
    fn new(width: u32, height: u32) -> PyResult<Gfx> {
        if width == 0 || height == 0 {
            return Err(PyValueError::new_err("the picture is empty"));
        }
        let g = gfx::Gfx::offscreen((width, height)).map_err(wrong)?;
        Ok(Gfx { size: g.small_size(), full: (width, height), gpu_name: g.gpu_name.clone(), inner: Renderer::Own(Box::new(g)), filters: 0 })
    }

    /// Width and height of the small picture, in pixels.
    #[getter]
    fn size(&self) -> (f32, f32) {
        self.size
    }

    fn load_textures(&mut self, textures: Vec<Vec<u8>>) -> PyResult<u32> {
        // In a window they are loaded later, so mistakes have to be found now.
        if let Some((i, t)) = textures.iter().enumerate().find(|(_, t)| t.len() != TEX_SIZE * TEX_SIZE * 4) {
            return Err(PyValueError::new_err(format!("texture {i} has {} bytes, not {}. Make it with hotn.texture", t.len(), TEX_SIZE * TEX_SIZE * 4)));
        }
        if textures.len() + font::COUNT > 1024 {
            return Err(PyValueError::new_err(format!("{} textures are too many, the most is {}", textures.len(), 1024 - font::COUNT)));
        }
        match &mut self.inner {
            Renderer::Own(g) => g.load_textures(&textures).map_err(wrong),
            Renderer::Window(w) => {
                w.textures = Some(textures);
                Ok(font::COUNT as u32)
            }
        }
    }

    fn add_filter(&mut self, code: String) -> PyResult<u32> {
        match &mut self.inner {
            Renderer::Own(g) => {
                g.add_filter(&code).map_err(PyValueError::new_err)?;
            }
            Renderer::Window(w) => {
                // It is added later, so mistakes have to be found now.
                filter::check(&code).map_err(PyValueError::new_err)?;
                w.filters.push(code);
            }
        }
        self.filters += 1;
        Ok(self.filters - 1)
    }

    fn set_level(&mut self, level: &Level) -> PyResult<()> {
        match &mut self.inner {
            Renderer::Own(g) => g.set_level(&level.0).map_err(wrong),
            Renderer::Window(w) => {
                w.level = Some(level.0.clone());
                Ok(())
            }
        }
    }

    fn picture<'py>(&mut self, py: Python<'py>, frame: &mut Frame) -> PyResult<Bound<'py, PyBytes>> {
        Ok(PyBytes::new(py, &self.draw(frame)?))
    }

    fn save(&mut self, frame: &mut Frame, path: PathBuf) -> PyResult<()> {
        let rgba = self.draw(frame)?;
        // The picture has nothing to see through.
        let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut out = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), self.full.0, self.full.1);
        out.set_color(png::ColorType::Rgb);
        out.set_depth(png::BitDepth::Eight);
        out.write_header().and_then(|mut w| w.write_image_data(&rgb)).map_err(|e| wrong(e.to_string()))
    }
}

/// A ball, or a player.
#[pyclass(module = "hotn")]
struct Body(collide::Body);

/// The plain numbers and switches of a class.
macro_rules! fields {
    ($class:ident { $($get:ident $set:ident $field:ident: $type:ty),* $(,)? } $($rest:tt)*) => {
        #[pymethods]
        impl $class {
            $(
                #[getter]
                fn $get(&self) -> $type {
                    self.0.$field
                }

                #[setter]
                fn $set(&mut self, v: $type) {
                    self.0.$field = v;
                }
            )*
            $($rest)*
        }
    };
}

fields! {
    Body {
        radius set_radius radius: f32, height set_height height: f32, weight set_weight weight: f32, bounce set_bounce bounce: f32,
        grip set_grip grip: f32, gravity set_gravity gravity: f32, climb set_climb climb: f32, fixed set_fixed fixed: bool,
        grounded set_grounded grounded: bool,
    }

    #[staticmethod]
    fn ball(pos: V3, radius: f32) -> Body {
        Body(collide::Body::ball(pos.v(), radius))
    }

    #[staticmethod]
    fn player(foot: V3) -> Body {
        Body(collide::Body::player(foot.v()))
    }

    fn walk(&mut self, speed: V3) {
        self.0.walk(speed.v());
    }

    fn jump(&mut self, height: f32) -> bool {
        self.0.jump(height)
    }

    #[getter]
    fn pos(&self) -> T3 {
        self.0.pos.into()
    }

    #[setter]
    fn set_pos(&mut self, v: V3) {
        self.0.pos = v.v();
    }

    #[getter]
    fn speed(&self) -> T3 {
        self.0.speed.into()
    }

    #[setter]
    fn set_speed(&mut self, v: V3) {
        self.0.speed = v.v();
    }

    #[getter]
    fn eye(&self) -> T3 {
        self.0.eye().into()
    }

    #[getter]
    fn foot(&self) -> T3 {
        self.0.foot().into()
    }

    #[getter]
    fn turn(&self) -> (f32, f32, f32, f32) {
        self.0.turn.into()
    }

    #[setter]
    fn set_turn(&mut self, v: Numbers<4>) {
        self.0.turn = Quat::from_array(v.0).normalize();
    }

    #[getter]
    fn matrix(&self) -> Mat4 {
        Mat4(M4::from_rotation_translation(self.0.turn, self.0.pos))
    }

    fn __repr__(&self) -> String {
        format!("{:?}", self.0)
    }
}

/// Everything that can touch.
#[pyclass(module = "hotn")]
struct World {
    core: collide::World,
    bodies: Vec<Py<Body>>,
}

impl World {
    fn take_in(&mut self, py: Python) {
        self.core.bodies.clear();
        self.core.bodies.extend(self.bodies.iter().map(|b| b.borrow(py).0));
    }

    fn give_back(&self, py: Python) {
        for (theirs, ours) in self.bodies.iter().zip(&self.core.bodies) {
            theirs.borrow_mut(py).0 = *ours;
        }
    }
}

#[pymethods]
impl World {
    #[new]
    #[pyo3(signature = (level=None))]
    fn new(level: Option<&Level>) -> World {
        World { core: level.map_or_else(|| collide::World::new(&[], &[]), |l| collide::World::from_level(&l.0)), bodies: vec![] }
    }

    fn add(&mut self, py: Python, body: Py<Body>) -> PyResult<Py<Body>> {
        if self.bodies.iter().any(|b| b.is(&body)) {
            return Err(PyValueError::new_err("this body is in the world already"));
        }
        self.bodies.push(body.clone_ref(py));
        Ok(body)
    }

    fn remove(&mut self, body: Py<Body>) -> PyResult<()> {
        let i = self.bodies.iter().position(|b| b.is(&body)).ok_or_else(|| PyValueError::new_err("this body is not in the world"))?;
        self.bodies.remove(i);
        Ok(())
    }

    #[getter]
    fn bodies<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyTuple>> {
        PyTuple::new(py, &self.bodies)
    }

    #[getter]
    fn gravity(&self) -> f32 {
        self.core.gravity
    }

    #[setter]
    fn set_gravity(&mut self, v: f32) {
        self.core.gravity = v;
    }

    fn set_moving(&mut self, py: Python, frame: &Frame) {
        self.take_in(py);
        self.core.set_moving(&frame.0.solid);
    }

    fn is_free(&self, body: &Body) -> bool {
        self.core.is_free(&body.0)
    }

    fn step(&mut self, py: Python, seconds: f32) {
        self.take_in(py);
        self.core.step(seconds);
        self.give_back(py);
    }
}

/// Water, slime, lava or something of your own.
#[pyclass(module = "hotn")]
struct Liquid(liquid::Liquid);

/// Refuses sizes that would need endless memory.
fn room(min: Vec3, max: Vec3, drop: f32) -> PyResult<()> {
    if drop > 0.0 && drop.is_finite() && min.cmplt(max).all() {
        return Ok(());
    }
    Err(PyValueError::new_err("a liquid needs a drop above 0, and every number of min below that of max"))
}

fields! {
    Liquid {
        cloudy set_cloudy cloudy: f32, foam set_foam foam: f32, thick set_thick thick: f32, glows set_glows glows: bool,
        weight set_weight weight: f32, gravity set_gravity gravity: f32, limit set_limit limit: usize,
    }

    #[staticmethod]
    fn water(world: &World, min: V3, max: V3, drop: f32) -> PyResult<Liquid> {
        let (min, max) = (min.v(), max.v());
        room(min, max, drop)?;
        Ok(Liquid(liquid::Liquid::water(&world.core, min, max, drop)))
    }

    #[staticmethod]
    fn slime(world: &World, min: V3, max: V3, drop: f32) -> PyResult<Liquid> {
        let (min, max) = (min.v(), max.v());
        room(min, max, drop)?;
        Ok(Liquid(liquid::Liquid::slime(&world.core, min, max, drop)))
    }

    #[staticmethod]
    fn lava(world: &World, min: V3, max: V3, drop: f32) -> PyResult<Liquid> {
        let (min, max) = (min.v(), max.v());
        room(min, max, drop)?;
        Ok(Liquid(liquid::Liquid::lava(&world.core, min, max, drop)))
    }

    #[getter]
    fn color(&self) -> T3 {
        self.0.color.into()
    }

    #[setter]
    fn set_color(&mut self, v: V3) {
        self.0.color = v.v();
    }

    fn fill(&mut self, min: V3, max: V3) {
        self.0.fill(min.v(), max.v());
    }

    fn pour(&mut self, start: V3, radius: f32, speed: V3, seconds: f32) {
        self.0.pour(start.v(), radius, speed.v(), seconds);
    }

    fn clear(&mut self) {
        self.0.clear();
    }

    #[getter]
    fn drops(&self) -> Vec<T3> {
        self.0.drops().map(T3::from).collect()
    }

    /// `height` of the liquid at this place.
    #[pyo3(name = "height")]
    fn height_at(&self, x: f32, z: f32) -> Option<f32> {
        self.0.height(x, z)
    }

    fn splash(&mut self, at: V3, radius: f32, speed: f32) {
        self.0.splash(at.v(), radius, speed);
    }

    #[pyo3(signature = (seconds, world=None))]
    fn step(&mut self, py: Python, seconds: f32, world: Option<PyRefMut<World>>) {
        match world {
            None => self.0.step(seconds, &mut []),
            Some(mut w) => {
                w.take_in(py);
                self.0.step(seconds, &mut w.core.bodies);
                w.give_back(py);
            }
        }
    }

    fn draw(&self, frame: &mut Frame, light: Light) {
        self.0.draw(&mut frame.0, light.0);
    }
}

/// Keys and mouse.
#[pyclass(module = "hotn")]
struct Input(app::Input);

fn key(name: &str) -> PyResult<app::Key> {
    key_named(name).ok_or_else(|| PyValueError::new_err(format!("there is no key called {name:?}. Try 'w', 'space', 'up', 'shift', 'escape' or 'f1'")))
}

#[pymethods]
impl Input {
    fn down(&self, key: &str) -> PyResult<bool> {
        Ok(self.0.down(self::key(key)?))
    }

    fn pressed(&self, key: &str) -> PyResult<bool> {
        Ok(self.0.pressed(self::key(key)?))
    }

    #[getter]
    fn wasd(&self) -> (f32, f32) {
        self.0.wasd().into()
    }

    #[getter]
    fn mouse(&self) -> (f32, f32) {
        self.0.mouse().into()
    }

    #[getter]
    fn mouse_moved(&self) -> (f32, f32) {
        self.0.mouse_moved().into()
    }

    #[getter]
    fn wheel(&self) -> f32 {
        self.0.wheel()
    }

    #[getter]
    fn mouse_down(&self) -> bool {
        self.0.mouse_down()
    }

    #[getter]
    fn clicked(&self) -> bool {
        self.0.clicked()
    }

    #[getter]
    fn right_down(&self) -> bool {
        self.0.right_down()
    }

    #[getter]
    fn right_clicked(&self) -> bool {
        self.0.right_clicked()
    }

    #[getter]
    fn dropped(&self) -> Vec<PathBuf> {
        self.0.dropped().to_vec()
    }
}

/// What `run` hands to your function for every frame.
#[pyclass(module = "hotn", get_all)]
struct Context {
    gfx: Py<Gfx>,
    frame: Py<Frame>,
    input: Py<Input>,
    /// Seconds since the first frame.
    time: f32,
    /// Seconds since the last frame, at most 0.1.
    seconds: f32,
    /// Width and height of the small picture.
    size: (f32, f32),
    #[pyo3(name = "_quit")]
    quit: bool,
}

#[pymethods]
impl Context {
    fn look(&self, py: Python, camera: Camera) {
        self.frame.borrow_mut(py).0.look(&camera.0, self.size);
    }

    fn ui(&self, py: Python) -> Ui {
        Ui { frame: self.frame.clone_ref(py), w: self.size.0, h: self.size.1 }
    }

    fn quit(&mut self) {
        self.quit = true;
    }
}

/// What the window keeps between frames.
struct Shell {
    state: Py<PyAny>,
    context: Py<Context>,
}

/// Loads what Python asked for since the last time.
fn load(py: Python, theirs: &Py<Gfx>, gfx: &mut gfx::Gfx) -> Result<(), String> {
    match &mut theirs.borrow_mut(py).inner {
        Renderer::Window(w) => std::mem::take(w).load(gfx),
        Renderer::Own(_) => Ok(()),
    }
}

/// Opens a window and stays until it is closed.
#[pyfunction]
#[pyo3(signature = (title, start, draw, size=(1280, 720), vsync=true))]
fn run(py: Python, title: &str, start: Option<Py<PyAny>>, draw: Py<PyAny>, size: (u32, u32), vsync: bool) -> PyResult<()> {
    let raised: Arc<Mutex<Option<PyErr>>> = Arc::default();
    let (first, later) = (raised.clone(), raised.clone());
    let begin = move |g: &mut gfx::Gfx| {
        Python::attach(|py| {
            let go = || -> PyResult<Shell> {
                let size = g.small_size();
                let waiting = Renderer::Window(Waiting::default());
                let gfx = Py::new(py, Gfx { inner: waiting, size, full: (0, 0), gpu_name: g.gpu_name.clone(), filters: 0 })?;
                let state = start.map_or_else(|| Ok(py.None()), |s| s.call1(py, (&gfx,)))?;
                load(py, &gfx, g).map_err(wrong)?;
                let (frame, input) = (Py::new(py, Frame::new())?, Py::new(py, Input(app::Input::default()))?);
                Ok(Shell { state, context: Py::new(py, Context { gfx, frame, input, time: 0.0, seconds: 0.0, size, quit: false })? })
            };
            go().map_err(|e| {
                *first.lock().unwrap() = Some(e);
                "start failed".to_string()
            })
        })
    };
    let every = move |shell: &mut Shell, cx: &mut app::Context| {
        let result = Python::attach(|py| -> PyResult<bool> {
            // Otherwise Ctrl+C would have to wait for the window to close.
            py.check_signals()?;
            let context = shell.context.bind(py);
            let (theirs, frame) = {
                let mut c = context.borrow_mut();
                (c.time, c.seconds, c.size) = (cx.time, cx.seconds, cx.size());
                c.input.borrow_mut(py).0 = cx.input.clone();
                c.gfx.borrow_mut(py).size = cx.size();
                (c.gfx.clone_ref(py), c.frame.clone_ref(py))
            };
            // Python fills the engine's frame, and gets last frame's lists back to empty.
            std::mem::swap(&mut frame.borrow_mut(py).0, cx.frame);
            let result = draw.call1(py, (&shell.state, context));
            std::mem::swap(&mut frame.borrow_mut(py).0, cx.frame);
            result?;
            load(py, &theirs, cx.gfx).map_err(wrong)?;
            let quit = context.borrow().quit;
            Ok(quit)
        });
        match result {
            Ok(false) => {}
            Ok(true) => cx.quit(),
            Err(e) => {
                *later.lock().unwrap() = Some(e);
                cx.quit();
            }
        }
    };
    let app = App::new(title).size(size.0, size.1).vsync(vsync);
    // Other threads of Python can work while the window waits for the screen.
    let result = py.detach(|| app.run(begin, every));
    let raised = raised.lock().unwrap().take();
    match raised {
        Some(e) => Err(e),
        None => result.map_err(wrong),
    }
}

/// Makes textures, for `Gfx.load_textures`.
#[pymodule]
mod textures {
    use super::*;

    #[pyfunction]
    fn plain<'py>(py: Python<'py>, color: [u8; 3]) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &texture::plain(color))
    }

    #[pyfunction]
    fn checker<'py>(py: Python<'py>, a: [u8; 3], b: [u8; 3], squares: usize) -> Bound<'py, PyBytes> {
        PyBytes::new(py, &texture::checker(a, b, squares))
    }

    #[pyfunction]
    fn paint<'py>(py: Python<'py>, color: Bound<'py, PyAny>) -> PyResult<Bound<'py, PyBytes>> {
        let mut out = Vec::with_capacity(TEX_SIZE * TEX_SIZE * 4);
        for i in 0..TEX_SIZE * TEX_SIZE {
            let c: Vec<u8> = color.call1((i % TEX_SIZE, i / TEX_SIZE))?.try_iter()?.map(|v| v?.extract()).collect::<PyResult<_>>()?;
            match c[..] {
                [r, g, b] => out.extend([r, g, b, 255]),
                [r, g, b, a] => out.extend([r, g, b, a]),
                _ => return Err(PyValueError::new_err(format!("a colour has 3 or 4 numbers, not {}", c.len()))),
            }
        }
        Ok(PyBytes::new(py, &out))
    }

    #[pyfunction]
    fn from_rgba<'py>(py: Python<'py>, width: usize, height: usize, pixels: Vec<u8>) -> PyResult<Bound<'py, PyBytes>> {
        let need = width.checked_mul(height).and_then(|n| n.checked_mul(4));
        if need != Some(pixels.len()) || pixels.is_empty() {
            return Err(PyValueError::new_err(format!("{width} x {height} RGBA pixels do not have {} bytes", pixels.len())));
        }
        Ok(PyBytes::new(py, &texture::from_rgba(width, height, &pixels)))
    }
}

/// Hack old things new: a small 3D renderer that looks like an old console.
#[pymodule]
mod hotn {
    use super::*;
    #[pymodule_export]
    use super::{run, Body, Camera, Context, Frame, Gfx, Input, Level, Light, Liquid, Mat4, Model, Shapes, Ui, World};

    #[pymodule_init]
    fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
        let texture = pyo3::wrap_pymodule!(textures)(m.py());
        m.add("texture", &texture)?;
        // So that `from hotn.texture import plain` works.
        m.py().import("sys")?.getattr("modules")?.set_item("hotn.texture", texture)?;
        for (name, v) in [
            ("WHITE", font::WHITE), ("HALO", font::HALO), ("EMISSIVE", gfx::EMISSIVE), ("MIRROR", gfx::MIRROR), ("SKY", gfx::SKY), ("SOFT", gfx::SOFT),
            ("TEX_SIZE", TEX_SIZE as u32), ("MAX_LIGHTS", gfx::MAX_LIGHTS as u32),
        ] {
            m.add(name, v)?;
        }
        m.add("__version__", env!("CARGO_PKG_VERSION"))
    }
}
