//! Vulkan 1.0 renderer. The scene is drawn into a small picture, which a second pass scales up.
//! Without a window it renders off screen, which is what screenshots and tests use.

use crate::cull::{footprint, Chunks, Rect, View};
use ash::{khr, vk, Device, Entry, Instance};
use glam::{Mat4, Vec2, Vec3};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use std::ffi::{c_char, CStr};

pub const TEX_SIZE: usize = 128;
pub const MAX_LIGHTS: usize = 24;
const FRAMES: usize = 2;
const MAX_DYNAMIC: usize = 400_000;
/// Width and height of the shadow map.
const SHADOW_SIZE: u32 = 2048;

pub const GUN: u32 = 1024;
pub const UI: u32 = 2048;
pub const GLOW: u32 = 4096;
pub const EMISSIVE: u32 = 8192;
pub const WORLD: u32 = 16384;
pub const SOFT: u32 = 32768;
pub const SKY: u32 = 65536;
/// Reflects where it lies on the plane given to [`Globals::set_mirror`].
pub const MIRROR: u32 = 131072;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub tex: u32,
    pub color: [f32; 4],
}

/// A corner of the level mesh, which holds the clean and the ruined city at once.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LevelVertex {
    pub(crate) pos: [f32; 3],
    uv: [f32; 2],
    pub(crate) tex: u32,
    /// Light, and when it changes. Half precision, like the two below.
    color: [u16; 4],
    /// Light after the change, then 1 if snow can settle here, plus 2 if it falls when it goes.
    color2: [u16; 4],
    /// Drawn from the first level of ruin up to the second.
    life: [u16; 2],
}

impl LevelVertex {
    pub fn new(pos: [f32; 3], uv: [f32; 2], tex: u32, color: [f32; 3], color2: [f32; 3], turn: f32, life: [f32; 2], extra: f32) -> LevelVertex {
        let ([r, g, b], [r2, g2, b2]) = (color, color2);
        LevelVertex { pos, uv, tex, color: [r, g, b, turn].map(half), color2: [r2, g2, b2, extra].map(half), life: life.map(half) }
    }

    /// Its life, exactly as the shader sees it.
    pub(crate) fn life(&self) -> (f32, f32) {
        (unhalf(self.life[0]), unhalf(self.life[1]))
    }

    pub(crate) fn falls(&self) -> bool {
        unhalf(self.color2[3]) > 1.5
    }
}

/// A number in 16 bits, rounded to the nearest. Tiny values become zero.
fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let rounded = (bits & 0x7FFF_FFFF) + 0x1000;
    let exp = (rounded >> 23) as i32 - 112;
    match exp {
        ..=0 => sign,
        31.. => sign | 0x7BFF,
        _ => sign | (exp as u16) << 10 | (rounded >> 13 & 0x3FF) as u16,
    }
}

/// Undoes `half`.
fn unhalf(h: u16) -> f32 {
    let (sign, rest) = ((h as u32 & 0x8000) << 16, h as u32 & 0x7FFF);
    f32::from_bits(sign | if rest == 0 { 0 } else { (rest << 13) + (112 << 23) })
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Globals {
    pub view_proj: Mat4,
    pub gun_proj: Mat4,
    pub cam: [f32; 4],
    pub fog: [f32; 4],
    pub params: [f32; 4],
    /// How broken the level is, wobble, texture warp, light count.
    pub virus: [f32; 4],
    /// Circle count and soft edge of the infected areas, and how much snow lies.
    pub spread: [f32; 4],
    pub circles: [[f32; 4]; 8],
    pub refuge: [f32; 4],
    pub light_pos: [[f32; 4]; MAX_LIGHTS],
    pub light_col: [[f32; 4]; MAX_LIGHTS],
    pub post: [[f32; 4]; 4],
    /// World to shadow map. `set_sun` fills in this and `sun`.
    pub sun_proj: Mat4,
    /// Direction towards the sun, and how dark its shadows are.
    pub sun: [f32; 4],
    /// `Gfx::draw` fills this in.
    pub mirror_proj: Mat4,
    /// The mirror plane, as normal and offset. `set_mirror` fills it in.
    pub mirror: [f32; 4],
    /// How much the mirror shows, the size of a shadow map texel in metres, puddles and ripple.
    pub shine: [f32; 4],
    /// Where each spotlight points and the cosine of its half angle. Zero for lights that shine all round.
    pub light_dir: [[f32; 4]; MAX_LIGHTS],
    /// Set by `set_shading`.
    pub gloss: [f32; 4],
    /// Set by `set_bloom`.
    pub bloom: [f32; 4],
}

impl Globals {
    /// Adds a light that shines all round. False if there are `MAX_LIGHTS` already.
    pub fn add_light(&mut self, pos: Vec3, radius: f32, color: Vec3) -> bool {
        self.push_light(pos, radius, color, [0.0; 4])
    }

    /// Adds a spotlight. `angle` is from the middle of its cone to the edge, in radians and less than
    /// half a turn. False if there are `MAX_LIGHTS` already.
    pub fn add_spot(&mut self, pos: Vec3, dir: Vec3, radius: f32, angle: f32, color: Vec3) -> bool {
        let d = dir.normalize();
        self.push_light(pos, radius, color, [d.x, d.y, d.z, angle.cos()])
    }

    fn push_light(&mut self, pos: Vec3, radius: f32, color: Vec3, dir: [f32; 4]) -> bool {
        let i = self.virus[3] as usize;
        if i >= MAX_LIGHTS {
            return false;
        }
        self.light_pos[i] = pos.extend(radius).into();
        self.light_col[i] = color.extend(0.0).into();
        self.light_dir[i] = dir;
        self.virus[3] = (i + 1) as f32;
        true
    }

    /// Makes lights care about the shape of things. With `facing` at 1, surfaces turned away from a light
    /// get nothing from it, and at 0 all sides get the same. `highlight` is the strength of the bright spot
    /// where a surface throws a light back at the camera, and a higher `sharpness` (8 to 100) makes it smaller.
    pub fn set_shading(&mut self, facing: f32, highlight: f32, sharpness: f32) {
        self.gloss = [facing, highlight, sharpness, 0.0];
    }

    /// Lets bright parts of the picture glow. `from` is how bright a pixel has to be, from 0 to 1.
    pub fn set_bloom(&mut self, strength: f32, from: f32) {
        self.bloom = [strength, from.clamp(0.0, 0.99), 0.0, 0.0];
    }

    /// Lets a sun cast shadows within `radius` metres of `center`. `dir` points towards the sun, and
    /// should match the light that the vertex colours were made with. `dark` is 0 for no shadows
    /// and 1 for black ones. A smaller radius gives finer shadows.
    pub fn set_sun(&mut self, dir: Vec3, center: Vec3, radius: f32, dark: f32) {
        let dir = dir.normalize();
        let up = if dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        let view = Mat4::look_to_rh(Vec3::ZERO, -dir, up);
        // Moving in whole texels keeps the edges from crawling when the centre follows a camera.
        let texel = 2.0 * radius / SHADOW_SIZE as f32;
        let c = view.transform_point3(center);
        let (x, y) = ((c.x / texel).round() * texel, (c.y / texel).round() * texel);
        let deep = radius * 3.0;
        self.sun_proj = Mat4::orthographic_rh(x - radius, x + radius, y - radius, y + radius, -c.z - deep, -c.z + deep) * view;
        self.sun = [dir.x, dir.y, dir.z, dark];
        self.shine[1] = texel;
    }

    /// Makes surfaces with the `MIRROR` flag reflect where they lie on the plane through `point`.
    /// `normal` is the side it reflects on. `strength` goes from 0 to 1, and slanted views show more.
    pub fn set_mirror(&mut self, point: Vec3, normal: Vec3, strength: f32) {
        let n = normal.normalize();
        self.mirror = [n.x, n.y, n.z, -n.dot(point)];
        self.shine[0] = strength;
    }

    /// Breaks the mirror into puddles on level ground, for wet streets. `coverage` is about how much of the
    /// ground is under water, from 0 (the default: all of it mirrors evenly) to 1. `ripple` is how far the
    /// reflection trembles, in pixels of the small picture.
    pub fn set_puddles(&mut self, coverage: f32, ripple: f32) {
        self.shine[2] = coverage.clamp(0.0, 1.0);
        self.shine[3] = ripple.max(0.0);
    }

    /// Flips the world over at the mirror plane. None if there is no mirror or the camera is behind it.
    fn mirrored(&self) -> Option<Mat4> {
        let [x, y, z, w] = self.mirror;
        let n = Vec3::new(x, y, z);
        if self.shine[0] <= 0.0 || n.dot(Vec3::new(self.cam[0], self.cam[1], self.cam[2])) + w <= 0.0 {
            return None;
        }
        let axis = |v: Vec3| (v - 2.0 * n.dot(v) * n).extend(0.0);
        Some(Mat4::from_cols(axis(Vec3::X), axis(Vec3::Y), axis(Vec3::Z), (-2.0 * w * n).extend(1.0)))
    }
}

impl Default for Globals {
    fn default() -> Self {
        Globals {
            view_proj: Mat4::IDENTITY,
            gun_proj: Mat4::IDENTITY,
            cam: [0.0; 4],
            fog: [0.0; 4],
            params: [10.0, 60.0, 0.0, 0.0],
            virus: [0.0; 4],
            spread: [0.0, 1.0, 0.0, 0.0],
            circles: [[0.0; 4]; 8],
            refuge: [0.0; 4],
            light_pos: [[0.0; 4]; MAX_LIGHTS],
            light_col: [[0.0; 4]; MAX_LIGHTS],
            post: [[0.0; 4], [0.0; 4], [0.0; 4], [0.0, 1.0, 1.0, 0.0]],
            sun_proj: Mat4::IDENTITY,
            sun: [0.0; 4],
            mirror_proj: Mat4::IDENTITY,
            mirror: [0.0, 1.0, 0.0, 0.0],
            shine: [0.0; 4],
            light_dir: [[0.0; 4]; MAX_LIGHTS],
            gloss: [0.0; 4],
            bloom: [0.0; 4],
        }
    }
}

/// Everything that changes per frame, as triangle lists.
#[derive(Default)]
pub struct Frame {
    pub globals: Globals,
    /// Parts of the level mesh to draw, as (first index, count).
    pub level: Vec<(u32, u32)>,
    /// More parts of it that the camera does not see, but that cast shadows or show in the mirror.
    pub level_unseen: Vec<(u32, u32)>,
    pub solid: Vec<Vertex>,
    /// Added to the picture: glows, beams, sparks.
    pub add: Vec<Vertex>,
    /// Alpha blended: smoke.
    pub blend: Vec<Vertex>,
    pub gun: Vec<Vertex>,
    pub gun_add: Vec<Vertex>,
    pub ui: Vec<Vertex>,
}

impl Frame {
    pub fn clear(&mut self) {
        for list in [&mut self.solid, &mut self.add, &mut self.blend, &mut self.gun, &mut self.gun_add, &mut self.ui] {
            list.clear();
        }
        self.level.clear();
        self.level_unseen.clear();
        self.globals = Globals::default();
    }
}

type R<T> = Result<T, String>;

fn err<E: std::fmt::Display>(what: &str) -> impl Fn(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

struct Buffer {
    buf: vk::Buffer,
    mem: vk::DeviceMemory,
    map: *mut u8,
}

struct Image {
    img: vk::Image,
    mem: vk::DeviceMemory,
    view: vk::ImageView,
}

struct PerFrame {
    cmd: vk::CommandBuffer,
    fence: vk::Fence,
    acquired: vk::Semaphore,
    uniforms: Buffer,
    vertices: Buffer,
    set: vk::DescriptorSet,
}

struct Window {
    surface: vk::SurfaceKHR,
    surface_fn: khr::surface::Instance,
    swap_fn: khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
}

/// The parts that depend on the output size.
#[derive(Default)]
struct Sized {
    extent: vk::Extent2D,
    small: vk::Extent2D,
    scale: u32,
    color: Option<Image>,
    depth: Option<Image>,
    scene_fb: vk::Framebuffer,
    mirror_color: Option<Image>,
    mirror_depth: Option<Image>,
    mirror_fb: vk::Framebuffer,
    /// Two pictures a quarter of the size, to blur back and forth between.
    glow: Vec<Image>,
    glow_fbs: Vec<vk::Framebuffer>,
    tiny: vk::Extent2D,
    out_images: Vec<vk::Image>,
    out_views: Vec<vk::ImageView>,
    out_fbs: Vec<vk::Framebuffer>,
    rendered: Vec<vk::Semaphore>,
    offscreen: Option<Image>,
}

pub struct Gfx {
    _entry: Entry,
    instance: Instance,
    phys: vk::PhysicalDevice,
    mem_props: vk::PhysicalDeviceMemoryProperties,
    dev: Device,
    queue: vk::Queue,
    pool: vk::CommandPool,
    window: Option<Window>,
    out_format: vk::Format,
    out_linear: bool,
    depth_format: vk::Format,
    scene_pass: vk::RenderPass,
    post_pass: vk::RenderPass,
    glow_pass: vk::RenderPass,
    shadow_pass: vk::RenderPass,
    shadow: Option<Image>,
    shadow_fb: vk::Framebuffer,
    set_layout: vk::DescriptorSetLayout,
    pipe_layout: vk::PipelineLayout,
    desc_pool: vk::DescriptorPool,
    sampler: vk::Sampler,
    /// Indexed by the constants in `pipe`.
    pipes: Vec<vk::Pipeline>,
    frames: Vec<PerFrame>,
    frame_ix: usize,
    sized: Sized,
    atlas: Option<Image>,
    static_vb: Option<Buffer>,
    static_ib: Option<Buffer>,
    chunks: Chunks,
    /// For each texture layer, whether it has no holes.
    solid_layers: Vec<bool>,
    want: (u32, u32),
    vsync: bool,
    dirty: bool,
    pub gpu_name: String,
}

const COLOR: vk::Format = vk::Format::R8G8B8A8_SRGB;
const FAR: vk::ClearValue = vk::ClearValue { depth_stencil: vk::ClearDepthStencilValue { depth: 1.0, stencil: 0 } };

/// Places in `Gfx::pipes`.
mod pipe {
    pub const SOLID: usize = 0;
    pub const ADD: usize = 1;
    pub const BLEND: usize = 2;
    pub const UI: usize = 3;
    pub const POST: usize = 4;
    pub const LEVEL: usize = 5;
    pub const MIRROR_SOLID: usize = 6;
    pub const MIRROR_ADD: usize = 7;
    pub const MIRROR_BLEND: usize = 8;
    pub const MIRROR_LEVEL: usize = 9;
    pub const SHADOW_SOLID: usize = 10;
    pub const SHADOW_LEVEL: usize = 11;
    /// Without holes, so there is no need to look at the texture.
    pub const SHADOW_OPAQUE: usize = 12;
    pub const BRIGHT: usize = 13;
    pub const ACROSS: usize = 14;
    pub const DOWN: usize = 15;
}

impl Gfx {
    /// With `window` it draws there, and the window has to outlive the `Gfx`. Without, it draws off screen at `size`.
    pub fn new(
        window: Option<&(impl HasWindowHandle + HasDisplayHandle)>,
        size: (u32, u32),
        vsync: bool,
        validate: bool,
    ) -> R<Gfx> {
        unsafe {
            let entry = Entry::load().map_err(|_| {
                "Vulkan is not available on this computer. Update the graphics driver and try again.".to_string()
            })?;
            let app = vk::ApplicationInfo::default()
                .application_name(c"hotn")
                .api_version(vk::API_VERSION_1_0);
            let mut exts: Vec<*const c_char> = vec![];
            let handles = match window {
                Some(w) => {
                    let d = w.display_handle().map_err(err("display"))?.as_raw();
                    let h = w.window_handle().map_err(err("window"))?.as_raw();
                    exts.extend(ash_window::enumerate_required_extensions(d).map_err(err("window system"))?);
                    Some((d, h))
                }
                None => None,
            };
            let mut layers: Vec<*const c_char> = vec![];
            if validate {
                let name = c"VK_LAYER_KHRONOS_validation";
                let found = entry.enumerate_instance_layer_properties().unwrap_or_default();
                if found.iter().any(|l| l.layer_name_as_c_str() == Ok(name)) {
                    layers.push(name.as_ptr());
                } else {
                    eprintln!("validation layer not installed");
                }
            }
            let info = vk::InstanceCreateInfo::default()
                .application_info(&app)
                .enabled_extension_names(&exts)
                .enabled_layer_names(&layers);
            let instance = entry.create_instance(&info, None).map_err(err("Vulkan instance"))?;

            let surface = match handles {
                Some((d, h)) => {
                    let s = ash_window::create_surface(&entry, &instance, d, h, None).map_err(err("surface"))?;
                    Some((s, khr::surface::Instance::new(&entry, &instance)))
                }
                None => None,
            };

            // Prefer a discrete card, then an integrated one.
            let mut best: Option<(i32, vk::PhysicalDevice, u32)> = None;
            for pd in instance.enumerate_physical_devices().map_err(err("graphics cards"))? {
                let props = instance.get_physical_device_properties(pd);
                let has_swapchain = surface.is_none()
                    || instance.enumerate_device_extension_properties(pd).unwrap_or_default().iter()
                        .any(|e| e.extension_name_as_c_str() == Ok(khr::swapchain::NAME));
                if !has_swapchain {
                    continue;
                }
                for (i, q) in instance.get_physical_device_queue_family_properties(pd).iter().enumerate() {
                    let shows = surface.as_ref().is_none_or(|(s, f)| {
                        f.get_physical_device_surface_support(pd, i as u32, *s).unwrap_or(false)
                    });
                    if q.queue_flags.contains(vk::QueueFlags::GRAPHICS) && shows {
                        let score = match props.device_type {
                            vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                            vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                            vk::PhysicalDeviceType::VIRTUAL_GPU => 1,
                            _ => 0,
                        };
                        if best.is_none_or(|b| score > b.0) {
                            best = Some((score, pd, i as u32));
                        }
                        break;
                    }
                }
            }
            let (_, phys, family) = best.ok_or("No graphics card with Vulkan support was found.")?;
            let props = instance.get_physical_device_properties(phys);
            let gpu_name = props.device_name_as_c_str().unwrap_or(c"?").to_string_lossy().into_owned();
            let mem_props = instance.get_physical_device_memory_properties(phys);

            let prio = [1.0];
            let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&prio)];
            let dev_exts: Vec<*const c_char> =
                if surface.is_some() { vec![khr::swapchain::NAME.as_ptr()] } else { vec![] };
            let dev = instance
                .create_device(
                    phys,
                    &vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&dev_exts),
                    None,
                )
                .map_err(err("Vulkan device"))?;
            let queue = dev.get_device_queue(family, 0);
            let pool = dev
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(family)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .map_err(err("command pool"))?;

            let (mut out_format, mut out_linear) = (vk::Format::R8G8B8A8_UNORM, false);
            if let Some((s, f)) = &surface {
                let formats = f.get_physical_device_surface_formats(phys, *s).map_err(err("surface formats"))?;
                let pick = formats.iter()
                    .find(|f| matches!(f.format, vk::Format::B8G8R8A8_UNORM | vk::Format::R8G8B8A8_UNORM)
                        && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR)
                    .or(formats.first()).ok_or("The window has no usable colour format.")?;
                out_format = pick.format;
                out_linear = matches!(out_format, vk::Format::B8G8R8A8_SRGB | vk::Format::R8G8B8A8_SRGB);
            }
            let depth_format = [vk::Format::D32_SFLOAT, vk::Format::X8_D24_UNORM_PACK32, vk::Format::D16_UNORM]
                .into_iter()
                .find(|f| {
                    instance.get_physical_device_format_properties(phys, *f).optimal_tiling_features
                        .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
                })
                .ok_or("No depth format is available.")?;

            let scene_pass = make_pass(&dev, Some(COLOR), Some(depth_format), vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)?;
            let last = if surface.is_some() { vk::ImageLayout::PRESENT_SRC_KHR } else { vk::ImageLayout::TRANSFER_SRC_OPTIMAL };
            let post_pass = make_pass(&dev, Some(out_format), None, last)?;
            let glow_pass = make_pass(&dev, Some(COLOR), None, vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)?;
            // Every driver can both draw to and read from these two.
            let shadow_format = if depth_format == vk::Format::D32_SFLOAT { depth_format } else { vk::Format::D16_UNORM };
            let shadow_pass = make_pass(&dev, None, Some(shadow_format), vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)?;

            let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
            let bind = |i, t| vk::DescriptorSetLayoutBinding::default()
                .binding(i).descriptor_type(t).descriptor_count(1).stage_flags(stages);
            let binds = [
                bind(0, vk::DescriptorType::UNIFORM_BUFFER),
                bind(1, vk::DescriptorType::SAMPLER),
                bind(2, vk::DescriptorType::SAMPLED_IMAGE),
                bind(3, vk::DescriptorType::SAMPLED_IMAGE),
                bind(4, vk::DescriptorType::SAMPLED_IMAGE),
                bind(5, vk::DescriptorType::SAMPLED_IMAGE),
                bind(6, vk::DescriptorType::SAMPLED_IMAGE),
                bind(7, vk::DescriptorType::SAMPLED_IMAGE),
            ];
            let set_layout = dev
                .create_descriptor_set_layout(&vk::DescriptorSetLayoutCreateInfo::default().bindings(&binds), None)
                .map_err(err("descriptor layout"))?;
            let layouts = [set_layout];
            let pipe_layout = dev
                .create_pipeline_layout(&vk::PipelineLayoutCreateInfo::default().set_layouts(&layouts), None)
                .map_err(err("pipeline layout"))?;
            let n = FRAMES as u32;
            let sizes = [
                vk::DescriptorPoolSize { ty: vk::DescriptorType::UNIFORM_BUFFER, descriptor_count: n },
                vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLER, descriptor_count: n },
                vk::DescriptorPoolSize { ty: vk::DescriptorType::SAMPLED_IMAGE, descriptor_count: 6 * n },
            ];
            let desc_pool = dev
                .create_descriptor_pool(&vk::DescriptorPoolCreateInfo::default().max_sets(n).pool_sizes(&sizes), None)
                .map_err(err("descriptor pool"))?;
            let sampler = dev
                .create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::NEAREST)
                        .min_filter(vk::Filter::NEAREST)
                        .mipmap_mode(vk::SamplerMipmapMode::NEAREST)
                        .mip_lod_bias(-0.4)
                        .max_lod(16.0),
                    None,
                )
                .map_err(err("sampler"))?;
            let pipes = make_pipelines(&dev, pipe_layout, scene_pass, post_pass, shadow_pass, glow_pass)?;

            let mut gfx = Gfx {
                window: surface.map(|(surface, surface_fn)| Window {
                    surface,
                    surface_fn,
                    swap_fn: khr::swapchain::Device::new(&instance, &dev),
                    swapchain: vk::SwapchainKHR::null(),
                }),
                _entry: entry, instance, phys, mem_props, dev, queue, pool, out_format, out_linear, depth_format,
                scene_pass, post_pass, glow_pass, shadow_pass, shadow: None, shadow_fb: vk::Framebuffer::null(), set_layout, pipe_layout, desc_pool, sampler, pipes,
                frames: vec![], frame_ix: 0, sized: Sized::default(), atlas: None,
                static_vb: None, static_ib: None, chunks: Chunks::default(), solid_layers: vec![],
                want: size, vsync, dirty: false, gpu_name,
            };
            gfx.make_frames()?;
            gfx.make_shadow(shadow_format)?;
            gfx.make_sized()?;
            gfx.set_textures(&[vec![255; TEX_SIZE * TEX_SIZE * 4]])?;
            Ok(gfx)
        }
    }

    /// Size of the small picture in pixels. Interface coordinates use this.
    pub fn small_size(&self) -> (f32, f32) {
        (self.sized.small.width as f32, self.sized.small.height as f32)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        if (w, h) != self.want {
            self.want = (w, h);
            self.dirty = true;
        }
    }

    pub fn set_vsync(&mut self, on: bool) {
        if on != self.vsync {
            self.vsync = on;
            self.dirty = true;
        }
    }

    unsafe fn alloc(&self, req: vk::MemoryRequirements, flags: vk::MemoryPropertyFlags) -> R<vk::DeviceMemory> {
        let ix = (0..self.mem_props.memory_type_count)
            .find(|&i| req.memory_type_bits & (1 << i) != 0
                && self.mem_props.memory_types[i as usize].property_flags.contains(flags))
            .ok_or("no suitable graphics memory")?;
        let info = vk::MemoryAllocateInfo::default().allocation_size(req.size).memory_type_index(ix);
        self.dev.allocate_memory(&info, None).map_err(err("graphics memory"))
    }

    /// A buffer for the graphics card to fill and us to read. Without a cache, reading is very slow.
    unsafe fn read_buffer(&self, size: usize) -> R<Buffer> {
        let base = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let usage = vk::BufferUsageFlags::TRANSFER_DST;
        self.buffer_in(size, usage, base | vk::MemoryPropertyFlags::HOST_CACHED).or_else(|_| self.buffer_in(size, usage, base))
    }

    unsafe fn buffer(&self, size: usize, usage: vk::BufferUsageFlags, host: bool) -> R<Buffer> {
        self.buffer_in(size, usage, if host {
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
        } else {
            vk::MemoryPropertyFlags::DEVICE_LOCAL
        })
    }

    unsafe fn buffer_in(&self, size: usize, usage: vk::BufferUsageFlags, flags: vk::MemoryPropertyFlags) -> R<Buffer> {
        let info = vk::BufferCreateInfo::default().size(size.max(16) as u64).usage(usage);
        let buf = self.dev.create_buffer(&info, None).map_err(err("buffer"))?;
        let mem = self.alloc(self.dev.get_buffer_memory_requirements(buf), flags).inspect_err(|_| self.dev.destroy_buffer(buf, None))?;
        self.dev.bind_buffer_memory(buf, mem, 0).map_err(err("buffer memory"))?;
        let map = if flags.contains(vk::MemoryPropertyFlags::HOST_VISIBLE) {
            self.dev.map_memory(mem, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()).map_err(err("map"))? as *mut u8
        } else {
            std::ptr::null_mut()
        };
        Ok(Buffer { buf, mem, map })
    }

    unsafe fn free_buffer(&self, b: Buffer) {
        self.dev.destroy_buffer(b.buf, None);
        self.dev.free_memory(b.mem, None);
    }

    unsafe fn image(
        &self, w: u32, h: u32, layers: u32, mips: u32, format: vk::Format,
        usage: vk::ImageUsageFlags, aspect: vk::ImageAspectFlags, array: bool,
    ) -> R<Image> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width: w, height: h, depth: 1 })
            .mip_levels(mips)
            .array_layers(layers)
            .samples(vk::SampleCountFlags::TYPE_1)
            .usage(usage);
        let img = self.dev.create_image(&info, None).map_err(err("image"))?;
        let mem = self.alloc(self.dev.get_image_memory_requirements(img), vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        self.dev.bind_image_memory(img, mem, 0).map_err(err("image memory"))?;
        let view = self.view(img, format, aspect, layers, mips, array)?;
        Ok(Image { img, mem, view })
    }

    unsafe fn view(
        &self, img: vk::Image, format: vk::Format, aspect: vk::ImageAspectFlags, layers: u32, mips: u32, array: bool,
    ) -> R<vk::ImageView> {
        let ty = if array { vk::ImageViewType::TYPE_2D_ARRAY } else { vk::ImageViewType::TYPE_2D };
        let info = vk::ImageViewCreateInfo::default().image(img).view_type(ty).format(format).subresource_range(
            vk::ImageSubresourceRange {
                aspect_mask: aspect, base_mip_level: 0, level_count: mips, base_array_layer: 0, layer_count: layers,
            },
        );
        self.dev.create_image_view(&info, None).map_err(err("image view"))
    }

    unsafe fn free_image(&self, i: Image) {
        self.dev.destroy_image_view(i.view, None);
        self.dev.destroy_image(i.img, None);
        self.dev.free_memory(i.mem, None);
    }

    unsafe fn make_frames(&mut self) -> R<()> {
        for _ in 0..FRAMES {
            let info = vk::CommandBufferAllocateInfo::default().command_pool(self.pool).command_buffer_count(1);
            let cmd = self.dev.allocate_command_buffers(&info).map_err(err("command buffer"))?[0];
            let fence = self.dev
                .create_fence(&vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED), None)
                .map_err(err("fence"))?;
            let acquired = self.dev.create_semaphore(&Default::default(), None).map_err(err("semaphore"))?;
            let uniforms = self.buffer(size_of::<Globals>(), vk::BufferUsageFlags::UNIFORM_BUFFER, true)?;
            let vertices = self.buffer(MAX_DYNAMIC * size_of::<Vertex>(), vk::BufferUsageFlags::VERTEX_BUFFER, true)?;
            let layouts = [self.set_layout];
            let set = self.dev
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default().descriptor_pool(self.desc_pool).set_layouts(&layouts),
                )
                .map_err(err("descriptor set"))?[0];
            let b = [vk::DescriptorBufferInfo { buffer: uniforms.buf, offset: 0, range: vk::WHOLE_SIZE }];
            let s = [vk::DescriptorImageInfo::default().sampler(self.sampler)];
            let writes = [
                vk::WriteDescriptorSet::default().dst_set(set).dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER).buffer_info(&b),
                vk::WriteDescriptorSet::default().dst_set(set).dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER).image_info(&s),
            ];
            self.dev.update_descriptor_sets(&writes, &[]);
            self.frames.push(PerFrame { cmd, fence, acquired, uniforms, vertices, set });
        }
        Ok(())
    }

    unsafe fn make_shadow(&mut self, format: vk::Format) -> R<()> {
        let extent = vk::Extent2D { width: SHADOW_SIZE, height: SHADOW_SIZE };
        let map = self.image(SHADOW_SIZE, SHADOW_SIZE, 1, 1, format,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED, vk::ImageAspectFlags::DEPTH, false)?;
        self.shadow_fb = self.framebuffer(self.shadow_pass, &[map.view], extent)?;
        self.write_image(4, map.view);
        self.shadow = Some(map);
        self.blank(self.shadow_pass, self.shadow_fb, extent, &[FAR])
    }

    unsafe fn framebuffer(&self, pass: vk::RenderPass, views: &[vk::ImageView], e: vk::Extent2D) -> R<vk::Framebuffer> {
        self.dev.create_framebuffer(
            &vk::FramebufferCreateInfo::default().render_pass(pass).attachments(views)
                .width(e.width).height(e.height).layers(1), None,
        ).map_err(err("framebuffer"))
    }

    /// Clears a picture once, so that shaders may read it even if it is never drawn to.
    unsafe fn blank(&self, pass: vk::RenderPass, fb: vk::Framebuffer, extent: vk::Extent2D, clears: &[vk::ClearValue]) -> R<()> {
        self.one_time(|cmd| {
            let info = vk::RenderPassBeginInfo::default().render_pass(pass).framebuffer(fb)
                .render_area(vk::Rect2D { offset: vk::Offset2D::default(), extent }).clear_values(clears);
            self.dev.cmd_begin_render_pass(cmd, &info, vk::SubpassContents::INLINE);
            self.dev.cmd_end_render_pass(cmd);
        })
    }

    unsafe fn write_image(&self, binding: u32, view: vk::ImageView) {
        let info = [vk::DescriptorImageInfo::default()
            .image_view(view).image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        for f in &self.frames {
            let w = vk::WriteDescriptorSet::default().dst_set(f.set).dst_binding(binding)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE).image_info(&info);
            self.dev.update_descriptor_sets(&[w], &[]);
        }
    }

    unsafe fn drop_sized(&mut self) {
        let _ = self.dev.device_wait_idle();
        let s = std::mem::take(&mut self.sized);
        for fb in s.out_fbs.iter().chain(&s.glow_fbs).chain([&s.scene_fb, &s.mirror_fb]) {
            self.dev.destroy_framebuffer(*fb, None);
        }
        for v in s.out_views {
            self.dev.destroy_image_view(v, None);
        }
        for r in s.rendered {
            self.dev.destroy_semaphore(r, None);
        }
        for i in [s.color, s.depth, s.mirror_color, s.mirror_depth, s.offscreen].into_iter().flatten().chain(s.glow) {
            self.free_image(i);
        }
    }

    unsafe fn make_sized(&mut self) -> R<()> {
        self.drop_sized();
        let mut extent = vk::Extent2D { width: self.want.0, height: self.want.1 };
        let attach = vk::ImageUsageFlags::COLOR_ATTACHMENT;
        let mut offscreen = None;
        let mut out_views = vec![];
        let out_images;
        if let Some(w) = &self.window {
            let caps = w.surface_fn.get_physical_device_surface_capabilities(self.phys, w.surface).map_err(err("surface"))?;
            if caps.current_extent.width != u32::MAX {
                extent = caps.current_extent;
            }
            extent.width = extent.width.clamp(caps.min_image_extent.width, caps.max_image_extent.width);
            extent.height = extent.height.clamp(caps.min_image_extent.height, caps.max_image_extent.height);
            if extent.width == 0 || extent.height == 0 {
                return Ok(()); // minimised, try again later
            }
            let modes = w.surface_fn.get_physical_device_surface_present_modes(self.phys, w.surface).unwrap_or_default();
            let mode = [vk::PresentModeKHR::MAILBOX, vk::PresentModeKHR::IMMEDIATE].into_iter()
                .find(|m| !self.vsync && modes.contains(m)).unwrap_or(vk::PresentModeKHR::FIFO);
            let mut count = caps.min_image_count + 1;
            if caps.max_image_count > 0 {
                count = count.min(caps.max_image_count);
            }
            let alpha = [
                vk::CompositeAlphaFlagsKHR::OPAQUE, vk::CompositeAlphaFlagsKHR::INHERIT,
                vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED, vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
            ].into_iter().find(|a| caps.supported_composite_alpha.contains(*a)).unwrap_or(vk::CompositeAlphaFlagsKHR::OPAQUE);
            let old = w.swapchain;
            let info = vk::SwapchainCreateInfoKHR::default()
                .surface(w.surface).min_image_count(count).image_format(self.out_format)
                .image_color_space(vk::ColorSpaceKHR::SRGB_NONLINEAR).image_extent(extent).image_array_layers(1)
                .image_usage(attach).pre_transform(caps.current_transform).composite_alpha(alpha)
                .present_mode(mode).clipped(true).old_swapchain(old);
            let new = w.swap_fn.create_swapchain(&info, None).map_err(err("swapchain"))?;
            if old != vk::SwapchainKHR::null() {
                w.swap_fn.destroy_swapchain(old, None);
            }
            out_images = w.swap_fn.get_swapchain_images(new).map_err(err("swapchain images"))?;
            self.window.as_mut().unwrap().swapchain = new;
            for i in &out_images {
                out_views.push(self.view(*i, self.out_format, vk::ImageAspectFlags::COLOR, 1, 1, false)?);
            }
        } else {
            let i = self.image(extent.width, extent.height, 1, 1, self.out_format,
                attach | vk::ImageUsageFlags::TRANSFER_SRC, vk::ImageAspectFlags::COLOR, false)?;
            out_images = vec![i.img];
            out_views.push(self.view(i.img, self.out_format, vk::ImageAspectFlags::COLOR, 1, 1, false)?);
            offscreen = Some(i);
        }

        // Whole-number scaling keeps every pixel square and the same size.
        let scale = ((extent.height as f32 / 270.0).round() as u32).max(1);
        let small = vk::Extent2D { width: extent.width.div_ceil(scale), height: extent.height.div_ceil(scale) };
        let color = || self.image(small.width, small.height, 1, 1, COLOR,
            attach | vk::ImageUsageFlags::SAMPLED, vk::ImageAspectFlags::COLOR, false);
        let depth = || self.image(small.width, small.height, 1, 1, self.depth_format,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT, vk::ImageAspectFlags::DEPTH, false);
        let (color, depth, mirror_color, mirror_depth) = (color()?, depth()?, color()?, depth()?);
        let scene_fb = self.framebuffer(self.scene_pass, &[color.view, depth.view], small)?;
        let mirror_fb = self.framebuffer(self.scene_pass, &[mirror_color.view, mirror_depth.view], small)?;
        self.blank(self.scene_pass, mirror_fb, small, &[vk::ClearValue::default(), FAR])?;
        let tiny = vk::Extent2D { width: small.width.div_ceil(4), height: small.height.div_ceil(4) };
        let (mut glow, mut glow_fbs) = (vec![], vec![]);
        for binding in [6, 7] {
            let i = self.image(tiny.width, tiny.height, 1, 1, COLOR,
                attach | vk::ImageUsageFlags::SAMPLED, vk::ImageAspectFlags::COLOR, false)?;
            let fb = self.framebuffer(self.glow_pass, &[i.view], tiny)?;
            self.blank(self.glow_pass, fb, tiny, &[vk::ClearValue::default()])?;
            self.write_image(binding, i.view);
            glow.push(i);
            glow_fbs.push(fb);
        }
        let mut out_fbs = vec![];
        let mut rendered = vec![];
        for v in &out_views {
            out_fbs.push(self.framebuffer(self.post_pass, &[*v], extent)?);
            rendered.push(self.dev.create_semaphore(&Default::default(), None).map_err(err("semaphore"))?);
        }
        self.write_image(3, color.view);
        self.write_image(5, mirror_color.view);
        self.sized = Sized {
            extent, small, scale, color: Some(color), depth: Some(depth), scene_fb,
            mirror_color: Some(mirror_color), mirror_depth: Some(mirror_depth), mirror_fb, glow, glow_fbs, tiny,
            out_images, out_views, out_fbs, rendered, offscreen,
        };
        self.dirty = false;
        Ok(())
    }

    unsafe fn one_time(&self, f: impl FnOnce(vk::CommandBuffer)) -> R<()> {
        let info = vk::CommandBufferAllocateInfo::default().command_pool(self.pool).command_buffer_count(1);
        let cmd = self.dev.allocate_command_buffers(&info).map_err(err("command buffer"))?[0];
        let begin = vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        self.dev.begin_command_buffer(cmd, &begin).map_err(err("record"))?;
        f(cmd);
        self.dev.end_command_buffer(cmd).map_err(err("record"))?;
        let cmds = [cmd];
        self.dev
            .queue_submit(self.queue, &[vk::SubmitInfo::default().command_buffers(&cmds)], vk::Fence::null())
            .map_err(err("upload"))?;
        self.dev.queue_wait_idle(self.queue).map_err(err("upload"))?;
        self.dev.free_command_buffers(self.pool, &cmds);
        Ok(())
    }

    /// Replaces the texture array. Every layer is TEX_SIZE square RGBA8.
    pub fn set_textures(&mut self, layers: &[Vec<u8>]) -> R<()> {
        unsafe {
            let _ = self.dev.device_wait_idle();
            let mips = TEX_SIZE.ilog2() + 1;
            let mut data: Vec<u8> = vec![];
            let mut regions = vec![];
            for (layer, base) in layers.iter().enumerate() {
                assert_eq!(base.len(), TEX_SIZE * TEX_SIZE * 4, "texture layer {layer} has the wrong size");
                let mut level = base.clone();
                let mut size = TEX_SIZE;
                for mip in 0..mips {
                    regions.push(vk::BufferImageCopy {
                        buffer_offset: data.len() as u64,
                        image_subresource: vk::ImageSubresourceLayers {
                            aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: mip,
                            base_array_layer: layer as u32, layer_count: 1,
                        },
                        image_extent: vk::Extent3D { width: size as u32, height: size as u32, depth: 1 },
                        ..Default::default()
                    });
                    data.extend_from_slice(&level);
                    if size > 1 {
                        level = half_size(&level, size);
                        size /= 2;
                    }
                }
            }
            let staging = self.buffer(data.len(), vk::BufferUsageFlags::TRANSFER_SRC, true)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), staging.map, data.len());
            let n = layers.len() as u32;
            let size = TEX_SIZE as u32;
            let img = self.image(size, size, n, mips, COLOR,
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST, vk::ImageAspectFlags::COLOR, true)?;
            let range = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR, base_mip_level: 0, level_count: mips,
                base_array_layer: 0, layer_count: n,
            };
            self.one_time(|cmd| {
                let to_dst = vk::ImageMemoryBarrier::default().image(img.img).subresource_range(range)
                    .old_layout(vk::ImageLayout::UNDEFINED).new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED).dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
                self.dev.cmd_pipeline_barrier(cmd, vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::TRANSFER, vk::DependencyFlags::empty(), &[], &[], &[to_dst]);
                self.dev.cmd_copy_buffer_to_image(cmd, staging.buf, img.img, vk::ImageLayout::TRANSFER_DST_OPTIMAL, &regions);
                let to_read = to_dst.old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE).dst_access_mask(vk::AccessFlags::SHADER_READ);
                self.dev.cmd_pipeline_barrier(cmd, vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::FRAGMENT_SHADER, vk::DependencyFlags::empty(), &[], &[], &[to_read]);
            })?;
            self.free_buffer(staging);
            self.write_image(2, img.view);
            if let Some(old) = self.atlas.replace(img) {
                self.free_image(old);
            }
            // The shader cuts away what has less than half the alpha. Smaller mips are averages, so they follow.
            self.solid_layers = layers.iter().map(|l| l.chunks_exact(4).all(|p| p[3] >= 128)).collect();
            self.chunks.set_layers(&self.solid_layers);
            Ok(())
        }
    }

    unsafe fn upload<T: Copy>(&self, data: &[T], usage: vk::BufferUsageFlags) -> R<Buffer> {
        let bytes = size_of_val(data);
        let staging = self.buffer(bytes, vk::BufferUsageFlags::TRANSFER_SRC, true)?;
        std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, staging.map, bytes);
        let out = self.buffer(bytes, usage | vk::BufferUsageFlags::TRANSFER_DST, false)?;
        self.one_time(|cmd| {
            self.dev.cmd_copy_buffer(cmd, staging.buf, out.buf, &[vk::BufferCopy { src_offset: 0, dst_offset: 0, size: bytes as u64 }]);
            let b = vk::MemoryBarrier::default().src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::VERTEX_ATTRIBUTE_READ | vk::AccessFlags::INDEX_READ);
            self.dev.cmd_pipeline_barrier(cmd, vk::PipelineStageFlags::TRANSFER, vk::PipelineStageFlags::VERTEX_INPUT,
                vk::DependencyFlags::empty(), &[b], &[], &[]);
        })?;
        self.free_buffer(staging);
        Ok(out)
    }

    /// Replaces the level mesh. `Frame::level` says which parts of it to draw.
    pub fn set_static(&mut self, vertices: &[LevelVertex], indices: &[u32]) -> R<()> {
        unsafe {
            let _ = self.dev.device_wait_idle();
            for b in [self.static_vb.take(), self.static_ib.take()].into_iter().flatten() {
                self.free_buffer(b);
            }
            self.chunks = Chunks::new(vertices, indices);
            self.chunks.set_layers(&self.solid_layers);
            if indices.is_empty() || vertices.is_empty() {
                return Ok(());
            }
            self.static_vb = Some(self.upload(vertices, vk::BufferUsageFlags::VERTEX_BUFFER)?);
            self.static_ib = Some(self.upload(indices, vk::BufferUsageFlags::INDEX_BUFFER)?);
            Ok(())
        }
    }

    /// Draws one frame. `capture` returns the finished picture as RGBA8, and works off screen only.
    pub fn draw(&mut self, frame: &mut Frame, capture: bool) -> R<Option<Vec<u8>>> {
        unsafe {
            if self.dirty || self.sized.extent.width == 0 {
                self.make_sized()?;
                if self.sized.extent.width == 0 {
                    return Ok(None);
                }
            }
            let f = &self.frames[self.frame_ix];
            self.dev.wait_for_fences(&[f.fence], true, u64::MAX).map_err(err("wait"))?;
            let mut image = 0;
            if let Some(w) = &self.window {
                match w.swap_fn.acquire_next_image(w.swapchain, u64::MAX, f.acquired, vk::Fence::null()) {
                    Ok((i, suboptimal)) => {
                        image = i;
                        self.dirty |= suboptimal;
                    }
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                        self.dirty = true;
                        return Ok(None);
                    }
                    Err(e) => return Err(format!("next frame: {e}")),
                }
            }
            self.dev.reset_fences(&[f.fence]).map_err(err("fence"))?;

            let s = &self.sized;
            frame.globals.params[2] = s.small.width as f32;
            frame.globals.params[3] = s.small.height as f32;
            frame.globals.post[3][0] = self.out_linear as u32 as f32;
            frame.globals.post[3][2] = s.scale as f32;
            let mirror = frame.globals.mirrored();
            match mirror {
                Some(m) => frame.globals.mirror_proj = frame.globals.view_proj * m,
                None => frame.globals.shine[0] = 0.0,
            }
            std::ptr::copy_nonoverlapping(&frame.globals as *const _ as *const u8, f.uniforms.map, size_of::<Globals>());
            // The interface goes in first so that it is never the part that runs out of room.
            let mut ranges = [(0u32, 0u32); 6];
            let mut used = 0;
            let lists = [&frame.ui, &frame.gun, &frame.gun_add, &frame.solid, &frame.add, &frame.blend];
            for (r, list) in ranges.iter_mut().zip(lists) {
                let n = list.len().min(MAX_DYNAMIC - used) / 3 * 3;
                std::ptr::copy_nonoverlapping(list.as_ptr(), (f.vertices.map as *mut Vertex).add(used), n);
                *r = (used as u32, n as u32);
                used += n;
            }
            let [ui, gun, gun_add, solid, add, blend] = ranges;

            let d = &self.dev;
            let cmd = f.cmd;
            d.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT)).map_err(err("record"))?;
            d.cmd_bind_descriptor_sets(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipe_layout, 0, &[f.set], &[]);
            let fog = frame.globals.fog;
            let clears = [
                vk::ClearValue { color: vk::ClearColorValue { float32: [fog[0], fog[1], fog[2], 1.0] } },
                FAR,
            ];
            let area = |e| vk::Rect2D { offset: vk::Offset2D::default(), extent: e };
            let port = |e: vk::Extent2D, near, far| vk::Viewport {
                x: 0.0, y: 0.0, width: e.width as f32, height: e.height as f32, min_depth: near, max_depth: far,
            };
            let begin = |pass, fb, e: vk::Extent2D, clears: &[vk::ClearValue], near| {
                d.cmd_begin_render_pass(cmd, &vk::RenderPassBeginInfo::default().render_pass(pass)
                    .framebuffer(fb).render_area(area(e)).clear_values(clears), vk::SubpassContents::INLINE);
                d.cmd_set_scissor(cmd, 0, &[area(e)]);
                d.cmd_set_viewport(cmd, 0, &[port(e, near, 1.0)]);
            };
            let bind = |p: usize| d.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipes[p]);
            let draw = |r: (u32, u32)| if r.1 > 0 { d.cmd_draw(cmd, r.1, 1, r.0, 0) };
            let draw_level = |p: usize, parts: &[(u32, u32)]| {
                if let (Some(vb), Some(ib), false) = (&self.static_vb, &self.static_ib, parts.is_empty()) {
                    bind(p);
                    d.cmd_bind_vertex_buffers(cmd, 0, &[vb.buf], &[0]);
                    d.cmd_bind_index_buffer(cmd, ib.buf, 0, vk::IndexType::UINT32);
                    for (start, count) in parts {
                        d.cmd_draw_indexed(cmd, *count, 1, *start, 0, 0);
                    }
                }
                d.cmd_bind_vertex_buffers(cmd, 0, &[f.vertices.buf], &[0]);
            };
            let g = &frame.globals;
            let (ruin, wobbles) = (g.virus[0], g.virus[1] > 0.0);
            let whole: [&[_]; 2] = [&frame.level, &frame.level_unseen];
            let view = View::new(g.view_proj, ruin).wobbling(wobbles);
            // Drawing is limited to the pixels that something will look at.
            let limit = |r: Rect, e: vk::Extent2D| {
                let size = Vec2::new(e.width as f32, e.height as f32);
                let (from, to) = (((r.min * 0.5 + 0.5) * size).floor(), ((r.max * 0.5 + 0.5) * size).ceil().min(size));
                d.cmd_set_scissor(cmd, 0, &[vk::Rect2D {
                    offset: vk::Offset2D { x: from.x as i32, y: from.y as i32 },
                    extent: vk::Extent2D { width: (to.x - from.x) as u32, height: (to.y - from.y) as u32 },
                }]);
            };
            // Corners snap to whole pixels, so allow for a few.
            let slack = Vec2::new(6.0 / s.small.width as f32, 6.0 / s.small.height as f32);
            let shiny = match mirror {
                None => None,
                Some(_) if wobbles => Some(Rect::WHOLE),
                Some(_) => self.chunks.shiny(&whole[..1], &[&frame.solid, &frame.blend, &frame.add], &view, g.view_proj).and_then(|r| r.grown(slack)),
            };
            if g.sun[3] > 0.0 {
                let e = vk::Extent2D { width: SHADOW_SIZE, height: SHADOW_SIZE };
                begin(self.shadow_pass, self.shadow_fb, e, &[FAR], 0.0);
                let cameras = [g.view_proj, g.mirror_proj];
                let seen = if wobbles { Some(Rect::WHOLE) } else { footprint(g.sun_proj, &cameras[..1 + shiny.is_some() as usize]) };
                // Lookups reach a few texels to the side.
                if let Some(r) = seen.and_then(|r| r.grown(Vec2::splat(32.0 / SHADOW_SIZE as f32))) {
                    limit(r, e);
                    let view = View::new(g.sun_proj, ruin).within(g.sun_proj, r);
                    draw_level(pipe::SHADOW_OPAQUE, &self.chunks.visible(&whole, &view, Some(true)));
                    draw_level(pipe::SHADOW_LEVEL, &self.chunks.visible(&whole, &view, Some(false)));
                    bind(pipe::SHADOW_SOLID);
                    draw(solid);
                }
                d.cmd_end_render_pass(cmd);
            }
            if let Some(r) = shiny {
                begin(self.scene_pass, s.mirror_fb, s.small, &clears, 0.1);
                limit(r, s.small);
                let mut view = View::new(g.mirror_proj, ruin).wobbling(wobbles).in_front_of(g.mirror);
                if !wobbles {
                    view = view.within(g.mirror_proj, r);
                }
                draw_level(pipe::MIRROR_LEVEL, &self.chunks.visible(&whole, &view, None));
                bind(pipe::MIRROR_SOLID);
                draw(solid);
                bind(pipe::MIRROR_BLEND);
                draw(blend);
                bind(pipe::MIRROR_ADD);
                draw(add);
                d.cmd_end_render_pass(cmd);
            }

            begin(self.scene_pass, s.scene_fb, s.small, &clears, 0.1);
            draw_level(pipe::LEVEL, &self.chunks.visible(&whole[..1], &view, None));
            bind(pipe::SOLID);
            draw(solid);
            bind(pipe::BLEND);
            draw(blend);
            bind(pipe::ADD);
            draw(add);
            // The gun lives in its own slice of the depth range, so it never pokes into walls.
            d.cmd_set_viewport(cmd, 0, &[port(s.small, 0.0, 0.1)]);
            bind(pipe::SOLID);
            draw(gun);
            bind(pipe::ADD);
            draw(gun_add);
            bind(pipe::UI);
            draw(ui);
            d.cmd_end_render_pass(cmd);

            if g.bloom[0] > 0.0 {
                for (p, to) in [(pipe::BRIGHT, 0), (pipe::ACROSS, 1), (pipe::DOWN, 0)] {
                    begin(self.glow_pass, s.glow_fbs[to], s.tiny, &clears[..1], 0.0);
                    bind(p);
                    d.cmd_draw(cmd, 3, 1, 0, 0);
                    d.cmd_end_render_pass(cmd);
                }
            }

            begin(self.post_pass, s.out_fbs[image as usize], s.extent, &clears[..1], 0.0);
            bind(pipe::POST);
            d.cmd_draw(cmd, 3, 1, 0, 0);
            d.cmd_end_render_pass(cmd);

            let (w, h) = (s.extent.width, s.extent.height);
            let bytes = (w * h * 4) as usize;
            let read = if capture && self.window.is_none() {
                let b = self.read_buffer(bytes)?;
                let region = vk::BufferImageCopy {
                    image_subresource: vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR, mip_level: 0, base_array_layer: 0, layer_count: 1,
                    },
                    image_extent: vk::Extent3D { width: w, height: h, depth: 1 },
                    ..Default::default()
                };
                self.dev.cmd_copy_image_to_buffer(cmd, s.out_images[0], vk::ImageLayout::TRANSFER_SRC_OPTIMAL, b.buf, &[region]);
                Some(b)
            } else {
                None
            };
            self.dev.end_command_buffer(cmd).map_err(err("record"))?;

            let cmds = [cmd];
            let (wait, signal) = ([f.acquired], [s.rendered[image as usize]]);
            let stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let mut submit = vk::SubmitInfo::default().command_buffers(&cmds);
            if self.window.is_some() {
                submit = submit.wait_semaphores(&wait).wait_dst_stage_mask(&stages).signal_semaphores(&signal);
            }
            self.dev.queue_submit(self.queue, &[submit], f.fence).map_err(err("submit"))?;
            if let Some(win) = &self.window {
                let (chains, ix) = ([win.swapchain], [image]);
                let info = vk::PresentInfoKHR::default().wait_semaphores(&signal).swapchains(&chains).image_indices(&ix);
                match win.swap_fn.queue_present(self.queue, &info) {
                    Ok(false) => {}
                    Ok(true) | Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => self.dirty = true,
                    Err(e) => return Err(format!("present: {e}")),
                }
            }
            let mut out = None;
            if let Some(b) = read {
                self.dev.wait_for_fences(&[f.fence], true, u64::MAX).map_err(err("wait"))?;
                out = Some(std::slice::from_raw_parts(b.map, bytes).to_vec());
                self.free_buffer(b);
            }
            self.frame_ix = (self.frame_ix + 1) % FRAMES;
            Ok(out)
        }
    }
}

impl Drop for Gfx {
    fn drop(&mut self) {
        unsafe {
            self.drop_sized();
            let frames = std::mem::take(&mut self.frames);
            for f in frames {
                self.dev.destroy_fence(f.fence, None);
                self.dev.destroy_semaphore(f.acquired, None);
                self.free_buffer(f.uniforms);
                self.free_buffer(f.vertices);
            }
            for b in [self.static_vb.take(), self.static_ib.take()].into_iter().flatten() {
                self.free_buffer(b);
            }
            if let Some(a) = self.atlas.take() {
                self.free_image(a);
            }
            self.dev.destroy_framebuffer(self.shadow_fb, None);
            if let Some(i) = self.shadow.take() {
                self.free_image(i);
            }
            for p in &self.pipes {
                self.dev.destroy_pipeline(*p, None);
            }
            self.dev.destroy_sampler(self.sampler, None);
            self.dev.destroy_descriptor_pool(self.desc_pool, None);
            self.dev.destroy_pipeline_layout(self.pipe_layout, None);
            self.dev.destroy_descriptor_set_layout(self.set_layout, None);
            self.dev.destroy_render_pass(self.scene_pass, None);
            self.dev.destroy_render_pass(self.post_pass, None);
            self.dev.destroy_render_pass(self.shadow_pass, None);
            self.dev.destroy_render_pass(self.glow_pass, None);
            self.dev.destroy_command_pool(self.pool, None);
            if let Some(w) = &self.window {
                w.swap_fn.destroy_swapchain(w.swapchain, None);
            }
            self.dev.destroy_device(None);
            if let Some(w) = &self.window {
                w.surface_fn.destroy_surface(w.surface, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

/// Averages 2x2 texels. Colour is weighted by alpha, so cut-out edges do not pick up dark fringes.
fn half_size(src: &[u8], size: usize) -> Vec<u8> {
    let half = size / 2;
    let mut out = Vec::with_capacity(half * half * 4);
    for y in 0..half {
        for x in 0..half {
            let at = |dx: usize, dy: usize| {
                let i = ((y * 2 + dy) * size + x * 2 + dx) * 4;
                [src[i] as u32, src[i + 1] as u32, src[i + 2] as u32, src[i + 3] as u32]
            };
            let px = [at(0, 0), at(1, 0), at(0, 1), at(1, 1)];
            let alpha: u32 = px.iter().map(|p| p[3]).sum();
            for c in 0..3 {
                let v = if alpha == 0 {
                    px.iter().map(|p| p[c]).sum::<u32>() / 4
                } else {
                    px.iter().map(|p| p[c] * p[3]).sum::<u32>() / alpha
                };
                out.push(v as u8);
            }
            out.push((alpha / 4) as u8);
        }
    }
    out
}

/// Ends with the picture in layout `last`: the colour if there is one, otherwise the depth.
unsafe fn make_pass(dev: &Device, color: Option<vk::Format>, depth: Option<vk::Format>, last: vk::ImageLayout) -> R<vk::RenderPass> {
    let att = |format, store, layout| vk::AttachmentDescription::default()
        .format(format).samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR).store_op(store)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE).stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .final_layout(layout);
    let mut atts = vec![];
    let mut c = vec![];
    if let Some(f) = color {
        c.push(vk::AttachmentReference { attachment: 0, layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL });
        atts.push(att(f, vk::AttachmentStoreOp::STORE, last));
    }
    let d = vk::AttachmentReference { attachment: atts.len() as u32, layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL };
    if let Some(f) = depth {
        atts.push(match color {
            Some(_) => att(f, vk::AttachmentStoreOp::DONT_CARE, vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
            None => att(f, vk::AttachmentStoreOp::STORE, last),
        });
    }
    let mut sub = vk::SubpassDescription::default().pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS).color_attachments(&c);
    if depth.is_some() {
        sub = sub.depth_stencil_attachment(&d);
    }
    let draws = vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
        | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS;
    let writes = vk::AccessFlags::COLOR_ATTACHMENT_WRITE | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
    let deps = [
        vk::SubpassDependency {
            src_subpass: vk::SUBPASS_EXTERNAL, dst_subpass: 0,
            src_stage_mask: draws | vk::PipelineStageFlags::FRAGMENT_SHADER, dst_stage_mask: draws,
            src_access_mask: writes, dst_access_mask: writes, ..Default::default()
        },
        vk::SubpassDependency {
            src_subpass: 0, dst_subpass: vk::SUBPASS_EXTERNAL,
            src_stage_mask: draws,
            dst_stage_mask: vk::PipelineStageFlags::FRAGMENT_SHADER | vk::PipelineStageFlags::TRANSFER,
            src_access_mask: writes,
            dst_access_mask: vk::AccessFlags::SHADER_READ | vk::AccessFlags::TRANSFER_READ, ..Default::default()
        },
    ];
    let subs = [sub];
    dev.create_render_pass(&vk::RenderPassCreateInfo::default().attachments(&atts).subpasses(&subs).dependencies(&deps), None)
        .map_err(err("render pass"))
}

unsafe fn make_pipelines(
    dev: &Device, layout: vk::PipelineLayout, scene: vk::RenderPass, post: vk::RenderPass, shadow: vk::RenderPass, glow: vk::RenderPass,
) -> R<Vec<vk::Pipeline>> {
    let module = |bytes: &[u8]| {
        let words = ash::util::read_spv(&mut std::io::Cursor::new(bytes)).map_err(err("shader"))?;
        dev.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&words), None).map_err(err("shader"))
    };
    let scene_mod = module(include_bytes!(concat!(env!("OUT_DIR"), "/scene.spv")))?;
    let post_mod = module(include_bytes!(concat!(env!("OUT_DIR"), "/post.spv")))?;

    let mut out = vec![];
    for kind in 0..=pipe::DOWN {
        let is_glow = kind >= pipe::BRIGHT;
        let is_post = kind == pipe::POST || is_glow;
        let is_level = matches!(kind, pipe::LEVEL | pipe::MIRROR_LEVEL | pipe::SHADOW_LEVEL | pipe::SHADOW_OPAQUE);
        let is_solid = matches!(kind, pipe::SOLID | pipe::MIRROR_SOLID | pipe::SHADOW_SOLID) || is_level;
        let is_mirror = matches!(kind, pipe::MIRROR_SOLID..=pipe::MIRROR_LEVEL);
        let is_shadow = matches!(kind, pipe::SHADOW_SOLID..=pipe::SHADOW_OPAQUE);
        let m = if is_post { post_mod } else { scene_mod };
        let (vs, fs) = match kind {
            pipe::LEVEL => (c"vs_level", c"fs"),
            pipe::MIRROR_LEVEL => (c"vs_level_mirror", c"fs_mirror"),
            pipe::SHADOW_LEVEL | pipe::SHADOW_OPAQUE => (c"vs_level_shadow", c"fs_shadow"),
            pipe::SHADOW_SOLID => (c"vs_shadow", c"fs_shadow"),
            pipe::BRIGHT => (c"vs", c"fs_bright"),
            pipe::ACROSS => (c"vs", c"fs_across"),
            pipe::DOWN => (c"vs", c"fs_down"),
            _ if is_mirror => (c"vs_mirror", c"fs_mirror"),
            _ => (c"vs", c"fs"),
        };
        let stage = |s, n: &'static CStr| vk::PipelineShaderStageCreateInfo::default().stage(s).module(m).name(n);
        let stages = [stage(vk::ShaderStageFlags::VERTEX, vs), stage(vk::ShaderStageFlags::FRAGMENT, fs)];
        let stages = if kind == pipe::SHADOW_OPAQUE { &stages[..1] } else { &stages };
        let binds = [vk::VertexInputBindingDescription {
            binding: 0, stride: if is_level { size_of::<LevelVertex>() } else { size_of::<Vertex>() } as u32, input_rate: vk::VertexInputRate::VERTEX,
        }];
        let att = |location, format, offset| vk::VertexInputAttributeDescription { location, binding: 0, format, offset };
        let atts = [
            att(0, vk::Format::R32G32B32_SFLOAT, 0),
            att(1, vk::Format::R32G32_SFLOAT, 12),
            att(2, vk::Format::R32_UINT, 20),
            att(3, vk::Format::R32G32B32A32_SFLOAT, 24),
        ];
        let level_atts = [
            atts[0],
            atts[1],
            atts[2],
            att(3, vk::Format::R16G16B16A16_SFLOAT, 24),
            att(4, vk::Format::R16G16B16A16_SFLOAT, 32),
            att(5, vk::Format::R16G16_SFLOAT, 40),
        ];
        let mut input = vk::PipelineVertexInputStateCreateInfo::default();
        if !is_post {
            input = input.vertex_binding_descriptions(&binds).vertex_attribute_descriptions(if is_level { &level_atts } else { &atts });
        }
        let asm = vk::PipelineInputAssemblyStateCreateInfo::default().topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let vp = vk::PipelineViewportStateCreateInfo::default().viewport_count(1).scissor_count(1);
        // Anything can block the sun, whichever way it faces.
        let cull = if is_solid && !is_shadow { vk::CullModeFlags::BACK } else { vk::CullModeFlags::NONE };
        let front = if is_mirror { vk::FrontFace::CLOCKWISE } else { vk::FrontFace::COUNTER_CLOCKWISE };
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL).cull_mode(cull).front_face(front).line_width(1.0)
            .depth_bias_enable(is_shadow).depth_bias_constant_factor(1.0).depth_bias_slope_factor(1.5);
        let ms = vk::PipelineMultisampleStateCreateInfo::default().rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(!is_post && kind != pipe::UI).depth_write_enable(is_solid).depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);
        let mut blend = vk::PipelineColorBlendAttachmentState::default().color_write_mask(vk::ColorComponentFlags::RGBA);
        let is_add = matches!(kind, pipe::ADD | pipe::MIRROR_ADD);
        if is_add || matches!(kind, pipe::BLEND | pipe::MIRROR_BLEND | pipe::UI) {
            let dst = if is_add { vk::BlendFactor::ONE } else { vk::BlendFactor::ONE_MINUS_SRC_ALPHA };
            // Where the interface covers the picture, its alpha drops, which keeps the bloom off.
            let dst_alpha = if kind == pipe::UI { vk::BlendFactor::ONE_MINUS_SRC_ALPHA } else { vk::BlendFactor::ONE };
            blend = blend.blend_enable(true)
                .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA).dst_color_blend_factor(dst).color_blend_op(vk::BlendOp::ADD)
                .src_alpha_blend_factor(vk::BlendFactor::ZERO).dst_alpha_blend_factor(dst_alpha).alpha_blend_op(vk::BlendOp::ADD);
        }
        let blends = [blend];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(if is_shadow { &[] } else { &blends });
        let dyns = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyns);
        let info = vk::GraphicsPipelineCreateInfo::default()
            .stages(stages).vertex_input_state(&input).input_assembly_state(&asm).viewport_state(&vp)
            .rasterization_state(&raster).multisample_state(&ms).depth_stencil_state(&depth).color_blend_state(&blend)
            .dynamic_state(&dynamic).layout(layout).render_pass(if is_glow { glow } else if is_post { post } else if is_shadow { shadow } else { scene });
        out.push(dev.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None).map_err(|(_, e)| format!("pipeline {kind}: {e}"))?[0]);
    }
    dev.destroy_shader_module(scene_mod, None);
    dev.destroy_shader_module(post_mod, None);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{half, unhalf};

    #[test]
    fn half_numbers() {
        for (v, h) in [(0.0, 0), (1.0, 0x3C00), (-2.0, 0xC000), (0.5, 0x3800), (9.0, 0x4880), (3.6, 0x4333), (1e9, 0x7BFF)] {
            assert_eq!(half(v), h, "{v}");
            assert_eq!(half(unhalf(h)), h, "{v}");
        }
    }
}
