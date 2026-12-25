// Scales the small picture up by whole pixels, reduces it to 15-bit colour with ordered
// dithering, and applies the damage the virus does to the "display".

struct Globals {
    view_proj: mat4x4<f32>,
    gun_proj: mat4x4<f32>,
    cam: vec4<f32>,
    fog: vec4<f32>,
    params: vec4<f32>,
    virus: vec4<f32>,
    spread: vec4<f32>,
    circles: array<vec4<f32>, 8>,
    refuge: vec4<f32>,
    light_pos: array<vec4<f32>, 24>,
    light_col: array<vec4<f32>, 24>,
    // [0] colour split, scanlines, tearing, block size
    // [1] noise, roll, hurt, fade to black
    // [2] tint rgb, tint amount
    // [3] output needs linear colour, brightness, scale, unused
    post: array<vec4<f32>, 4>,
    sun_proj: mat4x4<f32>,
    sun: vec4<f32>,
    mirror_proj: mat4x4<f32>,
    mirror: vec4<f32>,
    shine: vec4<f32>,
    light_dir: array<vec4<f32>, 24>, // where a spotlight points, cosine of its half angle. Zero for all round
    gloss: vec4<f32>,         // how much lights care about facing, highlights, their sharpness
    bloom: vec4<f32>,         // strength, brightness where it starts
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(3) var picture: texture_2d<f32>;
// A quarter of the picture's width and height.
@group(0) @binding(6) var glow: texture_2d<f32>;
@group(0) @binding(7) var glow_across: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

fn hash(p: vec2<f32>) -> f32 {
    var q = fract(vec3<f32>(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn fetch(p: vec2<f32>) -> vec3<f32> {
    let res = g.params.zw;
    let q = clamp(p, vec2<f32>(0.0), res - 1.0);
    return textureLoad(picture, vec2<i32>(q), 0).rgb;
}

/// What is bright enough to glow, averaged over 4x4 pixels. The interface lowers the alpha, and does not glow.
@fragment
fn fs_bright(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let corner = vec2<i32>(frag.xy) * 4;
    let last = vec2<i32>(g.params.zw) - 1;
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < 4; y++) {
        for (var x = 0; x < 4; x++) {
            let c = textureLoad(picture, min(corner + vec2<i32>(x, y), last), 0);
            let top = max(c.r, max(c.g, c.b));
            sum += c.rgb * c.a * max(top - g.bloom.y, 0.0) / max(top * (1.0 - g.bloom.y), 1e-3);
        }
    }
    return vec4<f32>(sum / 16.0, 1.0);
}

/// Weight of a pixel `k` steps away. All thirteen add up to one.
fn bell(k: i32) -> f32 {
    return exp(-f32(k * k) / 12.5) * 0.1614;
}

@fragment
fn fs_across(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(glow)) - 1;
    var sum = vec3<f32>(0.0);
    for (var k = -6; k <= 6; k++) {
        sum += textureLoad(glow, clamp(vec2<i32>(frag.xy) + vec2<i32>(k, 0), vec2<i32>(0), last), 0).rgb * bell(k);
    }
    return vec4<f32>(sum, 1.0);
}

@fragment
fn fs_down(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let last = vec2<i32>(textureDimensions(glow_across)) - 1;
    var sum = vec3<f32>(0.0);
    for (var k = -6; k <= 6; k++) {
        sum += textureLoad(glow_across, clamp(vec2<i32>(frag.xy) + vec2<i32>(0, k), vec2<i32>(0), last), 0).rgb * bell(k);
    }
    return vec4<f32>(sum, 1.0);
}

/// The glow at a pixel of the picture, blended between the four nearest.
fn glow_at(p: vec2<f32>) -> vec3<f32> {
    let q = clamp(p, vec2<f32>(0.0), g.params.zw - 1.0);
    let at = (q + 0.5) / 4.0 - 0.5;
    let i = vec2<i32>(floor(at));
    let f = fract(at);
    let last = vec2<i32>(textureDimensions(glow)) - 1;
    let a = textureLoad(glow, clamp(i, vec2<i32>(0), last), 0).rgb;
    let b = textureLoad(glow, clamp(i + vec2<i32>(1, 0), vec2<i32>(0), last), 0).rgb;
    let c = textureLoad(glow, clamp(i + vec2<i32>(0, 1), vec2<i32>(0), last), 0).rgb;
    let d = textureLoad(glow, clamp(i + vec2<i32>(1, 1), vec2<i32>(0), last), 0).rgb;
    return mix(mix(a, b, f.x), mix(c, d, f.x), f.y) * textureLoad(picture, vec2<i32>(q), 0).a;
}

fn bayer(p: vec2<u32>) -> f32 {
    // Four bits for each place in the 4x4 pattern, row by row.
    var rows = 0x6E4Cu;
    switch p.y & 3u {
        case 0u: { rows = 0xA280u; }
        case 2u: { rows = 0x91B3u; }
        case 3u: { rows = 0x5D7Fu; }
        default: {}
    }
    return (f32((rows >> ((p.x & 3u) * 4u)) & 15u) + 0.5) / 16.0;
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let res = g.params.zw;
    let scale = g.post[3].z;
    let px = floor(frag.xy / scale);
    var p = px;
    let t = g.cam.w;

    let roll = g.post[1].y;
    if roll > 0.0 { p.y = (p.y + floor(roll * res.y)) % res.y; }

    let tear = g.post[0].z;
    if tear > 0.0 {
        let tick = floor(t * 12.0);
        let band = floor(p.y / 9.0);
        if hash(vec2<f32>(band, tick)) < tear * 0.35 {
            p.x += floor((hash(vec2<f32>(tick, band + 7.0)) - 0.5) * 60.0 * tear);
        }
        let block = floor(p / vec2<f32>(24.0, 12.0));
        if hash(block + tick * 1.7) < tear * 0.05 {
            p += floor((vec2<f32>(hash(block + 3.0), hash(block + 9.0)) - 0.5) * 80.0);
        }
    }
    let block_size = max(1.0, floor(g.post[0].w));
    if block_size > 1.0 { p = floor(p / block_size) * block_size; }

    let split = floor(g.post[0].x * 5.0 + 0.5);
    var c = fetch(p);
    if split > 0.0 {
        c.r = fetch(p + vec2<f32>(split, 0.0)).r;
        c.b = fetch(p - vec2<f32>(split, 0.0)).b;
    }

    if g.bloom.x > 0.0 { c += glow_at(p) * g.bloom.x; }

    let hurt = g.post[1].z;
    let edge = distance(px / res, vec2<f32>(0.5)) * 1.4;
    c = mix(c, vec3<f32>(0.55, 0.0, 0.02), clamp(hurt * edge * edge, 0.0, 0.85));
    c *= 1.0 - 0.35 * edge * edge * edge;

    let lum = dot(c, vec3<f32>(0.3, 0.55, 0.15));
    c = mix(c, g.post[2].rgb * lum * 2.0, g.post[2].w);

    var s = pow(max(c * g.post[3].y, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
    if g.post[1].x > 0.0 { s += (hash(px + fract(t) * 91.0) - 0.5) * g.post[1].x * 0.5; }
    s = floor(clamp(s, vec3<f32>(0.0), vec3<f32>(1.0)) * 31.0 + bayer(vec2<u32>(px))) / 31.0;

    let scan = g.post[0].y;
    if scan > 0.0 {
        let row = fract(frag.y / scale);
        s *= 1.0 - scan * 0.45 * step(0.6, row);
    }
    s = clamp(s, vec3<f32>(0.0), vec3<f32>(1.0)) * (1.0 - g.post[1].w);
    if g.post[3].x > 0.5 { s = pow(s, vec3<f32>(2.2)); }
    return vec4<f32>(s, 1.0);
}
