//! Compiles the WGSL shaders to SPIR-V, so building needs only cargo and no Vulkan SDK.
use naga::back::spv;
use std::{env, fs, path::Path};

fn main() {
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=build.rs");
    let out = env::var("OUT_DIR").unwrap();
    for name in ["scene", "post"] {
        let path = format!("shaders/{name}.wgsl");
        let src = fs::read_to_string(&path).unwrap();
        let module = naga::front::wgsl::parse_str(&src)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string_with_path(&src, &path)));
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{path}: {:?}", e));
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
