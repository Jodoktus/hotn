//! The renderer for browsers: WebGPU, or WebGL 2 where that is missing. It makes the same passes from the
//! same shaders as the one in `vulkan.rs`; `build.rs` adapts the few lines that have to differ.

use crate::cull::{Chunks, Plan};
use crate::gfx::*;
use web_sys::HtmlCanvasElement;

const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The shader bindings that each kind of pass may touch. A picture cannot be bound while it is drawn to.
const BINDINGS: [&[u32]; 7] = [&[0, 1, 2, 4, 5, 8], &[0, 1, 2, 4, 8], &[0, 1, 2], &[0, 3], &[6], &[7], &[0, 3, 6]];
const SCENE: usize = 0;
const MIRROR_: usize = 1;
const SHADOW: usize = 2;
const BRIGHT: usize = 3;
const ACROSS: usize = 4;
const DOWN: usize = 5;
const POST: usize = 6;

struct Pipes {
    level: wgpu::RenderPipeline,
    solid: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    blend: wgpu::RenderPipeline,
}

/// The parts that depend on the output size.
struct Sized {
    small: (u32, u32),
    scale: u32,
    unit: u32,
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    mirror_color: wgpu::TextureView,
    mirror_depth: wgpu::TextureView,
    glow: [wgpu::TextureView; 2],
}

/// The renderer. It draws a [`Frame`] on a canvas.
pub struct Gfx {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    dev: wgpu::Device,
    queue: wgpu::Queue,
    layouts: Vec<wgpu::BindGroupLayout>,
    groups: Vec<wgpu::BindGroup>,
    scene: Pipes,
    mirror: Pipes,
    ui: wgpu::RenderPipeline,
    shadow_level: wgpu::RenderPipeline,
    shadow_opaque: wgpu::RenderPipeline,
    shadow_solid: wgpu::RenderPipeline,
    bright: wgpu::RenderPipeline,
    across: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    post: wgpu::RenderPipeline,
    /// Filters of your own.
    own: Vec<wgpu::RenderPipeline>,
    uniforms: wgpu::Buffer,
    vertices: wgpu::Buffer,
    sampler: wgpu::Sampler,
    /// Gives 1 where the shadow map is nearer to the sun.
    nearer: wgpu::Sampler,
    shadow: wgpu::TextureView,
    atlas: wgpu::TextureView,
    sized: Sized,
    level: Option<(wgpu::Buffer, wgpu::Buffer)>,
    chunks: Chunks,
    solid_layers: Vec<bool>,
    want: (u32, u32),
    lines: u32,
    dirty: bool,
    stretched: bool,
    /// What the graphics card is called.
    pub gpu_name: String,
}

fn bytes<T: Copy>(data: &[T]) -> &[u8] {
    // Only used on the vertex structs, `Globals` and indices, which are plain numbers without gaps.
    unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, size_of_val(data)) }
}

fn picture(dev: &wgpu::Device, (width, height): (u32, u32), format: wgpu::TextureFormat, read: bool) -> wgpu::TextureView {
    let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
    if read {
        usage |= wgpu::TextureUsages::TEXTURE_BINDING;
    }
    dev.create_texture(&wgpu::TextureDescriptor {
        label: None, size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1,
        dimension: wgpu::TextureDimension::D2, format, usage, view_formats: &[],
    }).create_view(&Default::default())
}

impl Sized {
    fn new(dev: &wgpu::Device, w: u32, h: u32, lines: u32) -> Sized {
        let (small, scale, unit) = small_picture(w, h, lines);
        let tiny = (small.0.div_ceil(4 * unit), small.1.div_ceil(4 * unit));
        Sized {
            small, scale, unit,
            color: picture(dev, small, COLOR, true),
            depth: picture(dev, small, DEPTH, false),
            mirror_color: picture(dev, small, COLOR, true),
            mirror_depth: picture(dev, small, DEPTH, false),
            glow: [picture(dev, tiny, COLOR, true), picture(dev, tiny, COLOR, true)],
        }
    }
}

fn upload_textures(dev: &wgpu::Device, queue: &wgpu::Queue, layers: &[Vec<u8>]) -> wgpu::TextureView {
    // WebGL takes one layer for a plain picture and six for the sides of a cube, so avoid those counts.
    let mut count = layers.len().max(2) as u32;
    if count % 6 == 0 {
        count += 1;
    }
    let size = TEX_SIZE as u32;
    let texture = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some("textures"), size: wgpu::Extent3d { width: size, height: size, depth_or_array_layers: count },
        mip_level_count: TEX_SIZE.ilog2() + 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: COLOR,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[],
    });
    for (layer, base) in layers.iter().enumerate() {
        for (mip, data) in mips(base, layer).iter().enumerate() {
            let size = size >> mip;
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture, mip_level: mip as u32,
                    origin: wgpu::Origin3d { x: 0, y: 0, z: layer as u32 }, aspect: wgpu::TextureAspect::All,
                },
                data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 4), rows_per_image: Some(size) },
                wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 },
            );
        }
    }
    texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

impl Gfx {
    /// Draws on `canvas`, at `size` real pixels.
    pub async fn for_canvas(canvas: HtmlCanvasElement, size: (u32, u32)) -> R<Gfx> {
        let instance = wgpu::util::new_instance_with_webgpu_detection(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL, ..Default::default()
        }).await;
        let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|_| "This browser offers neither WebGPU nor WebGL 2, or they are turned off.".to_string())?;
        let adapter = instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance, compatible_surface: Some(&surface), ..Default::default()
        }).await.map_err(err("no graphics in this browser"))?;
        let info = adapter.get_info();
        let api = if info.backend == wgpu::Backend::Gl { "WebGL 2" } else { "WebGPU" };
        let gpu_name = if info.name.is_empty() { api.to_string() } else { format!("{api}, {}", info.name) };
        let limits = wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (dev, queue) = adapter.request_device(&wgpu::DeviceDescriptor { required_limits: limits, ..Default::default() })
            .await.map_err(err("graphics device"))?;

        let caps = surface.get_capabilities(&adapter);
        // The last shader writes finished sRGB values. If it cannot, `draw` tells it.
        let format = caps.formats.iter().find(|f| !f.is_srgb()).or(caps.formats.first()).copied().ok_or("The canvas has no format.")?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT, format, width: 1, height: 1,
            present_mode: wgpu::PresentMode::Fifo, desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes.iter().copied().find(|m| *m == wgpu::CompositeAlphaMode::Opaque).unwrap_or(caps.alpha_modes[0]),
            view_formats: vec![],
        };

        let layouts: Vec<_> = BINDINGS.iter().map(|used| {
            let entries: Vec<_> = used.iter().map(|&binding| wgpu::BindGroupLayoutEntry {
                binding,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: match binding {
                    0 => wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    1 => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    8 => wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    _ => wgpu::BindingType::Texture {
                        sample_type: if binding == 4 { wgpu::TextureSampleType::Depth } else { wgpu::TextureSampleType::Float { filterable: false } },
                        multisampled: false,
                        view_dimension: if binding == 2 { wgpu::TextureViewDimension::D2Array } else { wgpu::TextureViewDimension::D2 },
                    },
                },
                count: None,
            }).collect();
            dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &entries })
        }).collect();

        let make = Maker::new(&dev, &layouts, include_str!(concat!(env!("OUT_DIR"), "/post.web.wgsl")));
        let pipes = |of: usize, vs: &str, vs_level: &str, fs: &str| Pipes {
            level: make.scene(of, vs_level, Some(fs), Kind::Level),
            solid: make.scene(of, vs, Some(fs), Kind::Solid),
            add: make.scene(of, vs, Some(fs), Kind::Add),
            blend: make.scene(of, vs, Some(fs), Kind::Blend),
        };
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"), size: size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let vertices = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vertices"), size: (MAX_DYNAMIC * size_of::<Vertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false,
        });
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat, address_mode_v: wgpu::AddressMode::Repeat, ..Default::default()
        });
        let nearer = dev.create_sampler(&wgpu::SamplerDescriptor { compare: Some(wgpu::CompareFunction::Greater), ..Default::default() });
        let layers = crate::font::textures();
        let mut gfx = Gfx {
            scene: pipes(SCENE, "vs", "vs_level", "fs"),
            mirror: pipes(MIRROR_, "vs_mirror", "vs_level_mirror", "fs_mirror"),
            ui: make.scene(SCENE, "vs", Some("fs"), Kind::Ui),
            shadow_level: make.scene(SHADOW, "vs_level_shadow", Some("fs_shadow"), Kind::Level),
            shadow_opaque: make.scene(SHADOW, "vs_level_shadow", None, Kind::Level),
            shadow_solid: make.scene(SHADOW, "vs_shadow", Some("fs_shadow"), Kind::Solid),
            bright: make.post(BRIGHT, "fs_bright", COLOR),
            across: make.post(ACROSS, "fs_across", COLOR),
            down: make.post(DOWN, "fs_down", COLOR),
            post: make.post(POST, "fs", format),
            own: vec![],
            shadow: picture(&dev, (SHADOW_SIZE, SHADOW_SIZE), DEPTH, true),
            atlas: upload_textures(&dev, &queue, &layers),
            solid_layers: without_holes(&layers),
            sized: Sized::new(&dev, 1, 1, LINES),
            surface, config, layouts, groups: vec![], uniforms, vertices, sampler, nearer, level: None, chunks: Chunks::default(),
            want: size, lines: LINES, dirty: true, stretched: false, gpu_name, dev, queue,
        };
        gfx.bind();
        gfx.make_sized();
        Ok(gfx)
    }

    /// Adds a filter of your own, and returns what to give to [`Globals::set_filter`]. [`crate::filter`] says what
    /// has to be in the code. The error says where a mistake is.
    pub fn add_filter(&mut self, code: &str) -> R<crate::filter::Filter> {
        crate::filter::check(code)?;
        let make = Maker::new(&self.dev, &self.layouts, &crate::filter::whole(code));
        self.own.push(make.post(POST, "fs", self.config.format));
        Ok(crate::filter::Filter::Own(self.own.len() as u32 - 1))
    }

    /// Width and height of the small picture in pixels.
    pub fn small_size(&self) -> (f32, f32) {
        (self.sized.small.0 as f32, self.sized.small.1 as f32)
    }

    /// Lets the browser do most of the scaling, which is much faster where there is no graphics card. The canvas
    /// then has fewer pixels than `resize` asks for, so the page has to give it a size in CSS, together with
    /// `image-rendering: pixelated`.
    pub fn set_stretched(&mut self, stretched: bool) {
        self.dirty |= stretched != self.stretched;
        self.stretched = stretched;
    }

    /// Width and height of the interface, which text, boxes and the mouse use. It is the same as `small_size`, unless
    /// [`Gfx::set_lines`] made the picture finer.
    pub fn ui_size(&self) -> (f32, f32) {
        let ((w, h), unit) = (self.small_size(), self.sized.unit.max(1) as f32);
        (w / unit, h / unit)
    }

    /// How many rows of pixels the small picture has, more or less. It is 270 at first, for the look of old consoles. More
    /// show finer things, and cost more. As pixels stay square, a window 1080 high can have 270, 360, 540 or 1080 of them.
    ///
    /// Text and the rest of the interface stay about as large as before: positions there are in pixels of
    /// [`Gfx::ui_size`].
    pub fn set_lines(&mut self, lines: u32) -> R<()> {
        if lines != self.lines {
            self.lines = lines;
            self.dirty = true;
            self.make_sized();
        }
        Ok(())
    }

    /// Tells it the new size of the window, in real pixels.
    pub fn resize(&mut self, w: u32, h: u32) {
        if (w, h) != self.want {
            self.want = (w, h);
            self.dirty = true;
        }
    }

    /// Browsers always wait for the screen, so this changes nothing here.
    pub fn set_vsync(&mut self, _on: bool) {}

    /// Leaves `dirty` on while there is nothing to draw on.
    fn make_sized(&mut self) {
        let most = self.dev.limits().max_texture_dimension_2d;
        let (w, h) = (self.want.0.min(most), self.want.1.min(most));
        if w == 0 || h == 0 {
            return;
        }
        self.sized = Sized::new(&self.dev, w, h, self.lines);
        let mut out = (w, h);
        if self.stretched && self.sized.scale > 2 {
            // Two pixels for each one of the small picture are enough, also for the scanlines.
            self.sized.scale = 2;
            out = (self.sized.small.0 * 2, self.sized.small.1 * 2);
        }
        (self.config.width, self.config.height) = out;
        self.surface.configure(&self.dev, &self.config);
        self.bind();
        self.dirty = false;
    }

    fn bind(&mut self) {
        let s = &self.sized;
        let resource = |binding| match binding {
            0 => self.uniforms.as_entire_binding(),
            1 => wgpu::BindingResource::Sampler(&self.sampler),
            8 => wgpu::BindingResource::Sampler(&self.nearer),
            _ => wgpu::BindingResource::TextureView(match binding {
                2 => &self.atlas,
                3 => &s.color,
                4 => &self.shadow,
                5 => &s.mirror_color,
                6 => &s.glow[0],
                _ => &s.glow[1],
            }),
        };
        self.groups = BINDINGS.iter().zip(&self.layouts).map(|(used, layout)| {
            let entries: Vec<_> = used.iter().map(|&binding| wgpu::BindGroupEntry { binding, resource: resource(binding) }).collect();
            self.dev.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &entries })
        }).collect();
    }

    /// Replaces all textures, also the ones that come with hotn: start with [`crate::font::textures`] to keep
    /// text working. [`Gfx::load_textures`] does that for you. Every layer is `TEX_SIZE` square RGBA8.
    pub fn set_textures(&mut self, layers: &[Vec<u8>]) -> R<()> {
        crate::gfx::check_layers(layers)?;
        self.atlas = upload_textures(&self.dev, &self.queue, layers);
        self.solid_layers = without_holes(layers);
        self.chunks.set_layers(&self.solid_layers);
        self.bind();
        Ok(())
    }

    /// Replaces the level mesh. `Frame::level` says which parts of it to draw. [`Gfx::set_level`] is easier.
    pub fn set_static(&mut self, vertices: &[LevelVertex], indices: &[u32]) -> R<()> {
        self.chunks = Chunks::new(vertices, indices);
        self.chunks.set_layers(&self.solid_layers);
        let upload = |contents: &[u8], usage| {
            let usage = usage | wgpu::BufferUsages::COPY_DST;
            let desc = wgpu::BufferDescriptor { label: None, size: contents.len() as u64, usage, mapped_at_creation: false };
            let buffer = self.dev.create_buffer(&desc);
            // In parts, because browsers can refuse to take many megabytes at once.
            const PART: usize = 1 << 20;
            for (i, part) in contents.chunks(PART).enumerate() {
                self.queue.write_buffer(&buffer, (i * PART) as u64, part);
            }
            buffer
        };
        self.level = (!indices.is_empty() && !vertices.is_empty())
            .then(|| (upload(bytes(vertices), wgpu::BufferUsages::VERTEX), upload(bytes(indices), wgpu::BufferUsages::INDEX)));
        Ok(())
    }

    /// Draws one frame. Reading the picture back is not possible here, so it always returns `None`.
    pub fn draw(&mut self, frame: &mut Frame, _capture: bool) -> R<Option<Vec<u8>>> {
        let own = frame.globals.own_filter();
        if let Some(n) = own.filter(|n| *n >= self.own.len()) {
            return Err(crate::filter::missing(n, self.own.len()));
        }
        if self.dirty {
            self.make_sized();
            if self.dirty {
                return Ok(None);
            }
        }
        let out = match self.surface.get_current_texture() {
            Ok(t) => t,
            Err(wgpu::SurfaceError::Timeout) => return Ok(None),
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.dirty = true;
                return Ok(None);
            }
            Err(e) => return Err(format!("next frame: {e}")),
        };
        let screen = out.texture.create_view(&Default::default());

        let s = &self.sized;
        let mirror = frame.prepare(s.small, s.scale, s.unit, self.config.format.is_srgb());
        self.queue.write_buffer(&self.uniforms, 0, bytes(std::slice::from_ref(&frame.globals)));
        let at = frame.pack(|first, list| {
            if !list.is_empty() {
                self.queue.write_buffer(&self.vertices, (first * size_of::<Vertex>()) as u64, bytes(list));
            }
        });
        let plan = Plan::new(frame, &self.chunks, mirror, s.small);
        let fog = frame.globals.fog.map(f64::from);
        let fog = wgpu::Color { r: fog[0], g: fog[1], b: fog[2], a: 1.0 };

        let mut enc = self.dev.create_command_encoder(&Default::default());
        let mut begin = |color: Option<&wgpu::TextureView>, depth: Option<(&wgpu::TextureView, wgpu::StoreOp)>, group: usize| {
            let color = color.map(|view| wgpu::RenderPassColorAttachment {
                view, depth_slice: None, resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(fog), store: wgpu::StoreOp::Store },
            });
            let colors = [color];
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: if colors[0].is_some() { &colors } else { &[] },
                depth_stencil_attachment: depth.map(|(view, store)| wgpu::RenderPassDepthStencilAttachment {
                    view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store }), stencil_ops: None,
                }),
                ..Default::default()
            }).forget_lifetime();
            pass.set_bind_group(0, &self.groups[group], &[]);
            pass
        };
        let draw = |pass: &mut wgpu::RenderPass, pipe: &wgpu::RenderPipeline, (first, count): (u32, u32)| {
            if count > 0 {
                pass.set_pipeline(pipe);
                pass.set_vertex_buffer(0, self.vertices.slice(..));
                pass.draw(first..first + count, 0..1);
            }
        };
        let draw_level = |pass: &mut wgpu::RenderPass, pipe: &wgpu::RenderPipeline, parts: &[(u32, u32)]| {
            if let (Some((vb, ib)), false) = (&self.level, parts.is_empty()) {
                pass.set_pipeline(pipe);
                pass.set_vertex_buffer(0, vb.slice(..));
                pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                for (first, count) in parts {
                    pass.draw_indexed(*first..first + count, 0, 0..1);
                }
            }
        };
        let view = |pass: &mut wgpu::RenderPass, near, far| {
            pass.set_viewport(0.0, 0.0, s.small.0 as f32, s.small.1 as f32, near, far);
        };

        if let Some(p) = &plan.shadow {
            let mut pass = begin(None, Some((&self.shadow, wgpu::StoreOp::Store)), SHADOW);
            let [x, y, w, h] = p.area;
            if w > 0 {
                pass.set_scissor_rect(x, y, w, h);
                draw_level(&mut pass, &self.shadow_opaque, &p.opaque);
                draw_level(&mut pass, &self.shadow_level, &p.level);
                draw(&mut pass, &self.shadow_solid, at.solid);
            }
        }
        if let Some(p) = &plan.mirror {
            let mut pass = begin(Some(&s.mirror_color), Some((&s.mirror_depth, wgpu::StoreOp::Discard)), MIRROR_);
            view(&mut pass, 0.1, 1.0);
            let [x, y, w, h] = p.area;
            pass.set_scissor_rect(x, y, w, h);
            draw_level(&mut pass, &self.mirror.level, &p.level);
            draw(&mut pass, &self.mirror.solid, at.solid);
            draw(&mut pass, &self.mirror.blend, at.blend);
            draw(&mut pass, &self.mirror.add, at.add);
        }
        {
            let mut pass = begin(Some(&s.color), Some((&s.depth, wgpu::StoreOp::Discard)), SCENE);
            view(&mut pass, 0.1, 1.0);
            draw_level(&mut pass, &self.scene.level, &plan.level);
            draw(&mut pass, &self.scene.solid, at.solid);
            draw(&mut pass, &self.scene.blend, at.blend);
            draw(&mut pass, &self.scene.add, at.add);
            // The gun lives in its own slice of the depth range, so it never pokes into walls.
            view(&mut pass, 0.0, 0.1);
            draw(&mut pass, &self.scene.solid, at.gun);
            draw(&mut pass, &self.scene.add, at.gun_add);
            draw(&mut pass, &self.ui, at.ui);
        }
        let mut cover = |to, pipe, group| {
            let mut pass = begin(Some(to), None, group);
            pass.set_pipeline(pipe);
            pass.draw(0..3, 0..1);
        };
        if frame.globals.bloom[0] > 0.0 {
            cover(&s.glow[0], &self.bright, BRIGHT);
            cover(&s.glow[1], &self.across, ACROSS);
            cover(&s.glow[0], &self.down, DOWN);
        }
        cover(&screen, own.map_or(&self.post, |n| &self.own[n]), POST);
        self.queue.submit([enc.finish()]);
        out.present();
        Ok(None)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Level,
    Solid,
    Add,
    Blend,
    Ui,
}

/// Makes pipelines.
struct Maker<'a> {
    dev: &'a wgpu::Device,
    layouts: Vec<wgpu::PipelineLayout>,
    scene: wgpu::ShaderModule,
    post: wgpu::ShaderModule,
}

impl Maker<'_> {
    fn new<'a>(dev: &'a wgpu::Device, groups: &[wgpu::BindGroupLayout], post: &str) -> Maker<'a> {
        let module = |label, code: &str| dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label), source: wgpu::ShaderSource::Wgsl(code.to_string().into()),
        });
        Maker {
            dev,
            layouts: groups.iter().map(|g| dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None, bind_group_layouts: &[g], push_constant_ranges: &[],
            })).collect(),
            scene: module("scene", include_str!(concat!(env!("OUT_DIR"), "/scene.web.wgsl"))),
            post: module("post", post),
        }
    }

    fn scene(&self, of: usize, vs: &str, fs: Option<&str>, kind: Kind) -> wgpu::RenderPipeline {
        let (is_shadow, is_solid) = (of == SHADOW, matches!(kind, Kind::Level | Kind::Solid));
        let blend = (!is_solid).then(|| wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: if kind == Kind::Add { wgpu::BlendFactor::One } else { wgpu::BlendFactor::OneMinusSrcAlpha },
                operation: wgpu::BlendOperation::Add,
            },
            // Where the interface covers the picture, its alpha drops, which keeps the bloom off.
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: if kind == Kind::Ui { wgpu::BlendFactor::OneMinusSrcAlpha } else { wgpu::BlendFactor::One },
                operation: wgpu::BlendOperation::Add,
            },
        });
        let targets = [Some(wgpu::ColorTargetState { format: COLOR, blend, write_mask: wgpu::ColorWrites::ALL })];
        let plain = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Float32x4];
        let level = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Uint32, 3 => Float16x4, 4 => Float16x4, 5 => Float16x2];
        let vertex = wgpu::VertexBufferLayout {
            array_stride: if kind == Kind::Level { size_of::<LevelVertex>() } else { size_of::<Vertex>() } as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: if kind == Kind::Level { &level } else { &plain },
        };
        self.dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(&self.layouts[of]),
            vertex: wgpu::VertexState { module: &self.scene, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[vertex] },
            primitive: wgpu::PrimitiveState {
                front_face: if of == MIRROR_ { wgpu::FrontFace::Cw } else { wgpu::FrontFace::Ccw },
                // Anything can block the sun, whichever way it faces.
                cull_mode: (is_solid && !is_shadow).then_some(wgpu::Face::Back),
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH, depth_write_enabled: is_solid,
                depth_compare: if kind == Kind::Ui { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::LessEqual },
                stencil: Default::default(),
                bias: if is_shadow { wgpu::DepthBiasState { constant: 1, slope_scale: 1.5, clamp: 0.0 } } else { Default::default() },
            }),
            multisample: Default::default(),
            fragment: fs.map(|fs| wgpu::FragmentState {
                module: &self.scene, entry_point: Some(fs), compilation_options: Default::default(),
                targets: if is_shadow { &[] } else { &targets },
            }),
            multiview: None,
            cache: None,
        })
    }

    fn post(&self, of: usize, fs: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        self.dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(fs),
            layout: Some(&self.layouts[of]),
            vertex: wgpu::VertexState { module: &self.post, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.post, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(format.into())],
            }),
            multiview: None,
            cache: None,
        })
    }
}
