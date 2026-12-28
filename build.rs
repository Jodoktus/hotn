//! Compiles the WGSL shaders to SPIR-V, so building needs only cargo and no Vulkan SDK. Browsers take WGSL
//! itself, but with a few changes.
use naga::back::spv;
use std::{env, fs, path::Path};

/// What has to differ in browsers: the text in the shader, how often it is there, and what goes in its place.
const WEB: &[(&str, usize, &str)] = &[
    // Up is up in WebGPU's clip space, and down in Vulkan's. WebGL cannot interpolate straight across the
    // picture. Multiplying by w here, and dividing it out again below, comes to the same.
    ("fn on_screen(v: Out) -> Out { return v; }", 1, "fn on_screen(v: Out) -> Out {
    var o = v;
    o.clip.y = -o.clip.y;
    o.uv_affine = o.uv * o.clip.w;
    return o;
}"),
    ("@interpolate(linear) uv_affine", 1, "uv_affine"),
    ("mix(i.uv, i.uv_affine, g.virus.z)", 1, "mix(i.uv, i.uv_affine * i.clip.w, g.virus.z)"),
    // WebGL cannot read single texels of a depth texture, only compare with them.
    ("var shadow_map: texture_depth_2d;", 1, "var shadow_map: texture_depth_2d;
@group(0) @binding(8) var nearer: sampler_comparison;"),
    ("select(0.0, 1.0, textureLoad(shadow_map, vec2<i32>(at) + vec2<i32>(x, y), 0) < c.z)", 1,
        "textureSampleCompareLevel(shadow_map, nearer, (floor(at) + vec2<f32>(f32(x), f32(y)) + 0.5) / size, c.z)"),
    // The Vulkan sampler has this bias built in. Samplers in browsers have none.
    ("textureSample(", 2, "textureSampleBias("),
    ("i32(i.tex & LAYER_MASK))", 2, "i32(i.tex & LAYER_MASK), -0.4)"),
];

/// Stands where a filter of your own would be.
const NO_FILTER: &str = "
fn effect(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> { return color; }
";

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=build.rs");
    let out = env::var("OUT_DIR").unwrap();
    for name in ["scene", "post"] {
        let path = format!("shaders/{name}.wgsl");
        let src = fs::read_to_string(&path).unwrap();
        let src = if name == "post" { format!("{src}{NO_FILTER}") } else { src };
        let mut web = src.clone();
        if name == "scene" {
            for (from, times, to) in WEB {
                assert_eq!(web.matches(from).count(), *times, "{path}: {from}");
                web = web.replace(from, to);
            }
        }
        check(&path, &web);
        fs::write(Path::new(&out).join(format!("{name}.web.wgsl")), web).unwrap();

        let (module, info) = check(&path, &src);
        let options = spv::Options {
            lang_version: (1, 0),
            // The projection matrix already flips Y for Vulkan.
            flags: spv::WriterFlags::empty(),
            ..Default::default()
        };
        let words = spv::write_vec(&module, &info, &options, None).unwrap();
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        fs::write(Path::new(&out).join(format!("{name}.spv")), bytes).unwrap();
    }
}

fn check(path: &str, src: &str) -> (naga::Module, naga::valid::ModuleInfo) {
    let module = naga::front::wgsl::parse_str(src).unwrap_or_else(|e| panic!("{}", e.emit_to_string_with_path(src, path)));
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
        .validate(&module)
        .unwrap_or_else(|e| panic!("{path}: {e:?}"));
    (module, info)
}
