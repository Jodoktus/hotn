// Scales the small picture up by whole pixels, reduces it to 15-bit colour with ordered
// dithering, and applies the damage the virus does to the "display" and the filter, if there is one.
//
// `effect`, at the end, is a filter that someone wrote themselves. `Gfx::add_filter` puts it in front of this file,
// so that the line numbers in error messages are right, and build.rs puts in one that does nothing.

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
    // [3] output needs linear colour, brightness, scale, how many pixels of the picture one of the interface is
    post: array<vec4<f32>, 4>,
    sun_proj: mat4x4<f32>,
    sun: vec4<f32>,
    mirror_proj: mat4x4<f32>,
    mirror: vec4<f32>,
    shine: vec4<f32>,
    light_dir: array<vec4<f32>, 24>, // where a spotlight points, cosine of its half angle. Zero for all round
    gloss: vec4<f32>,         // how much lights care about facing, highlights, their sharpness
    bloom: vec4<f32>,         // strength, brightness where it starts
    // [0] which filter, strength, size, unused
    // [1] values for a filter of your own
    look: array<vec4<f32>, 2>,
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

/// What is bright enough to glow, averaged over 4x4 pixels, or more in a finer picture. The interface lowers the alpha, and does not glow.
@fragment
fn fs_bright(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let cell = 4 * i32(g.post[3].w);
    let corner = vec2<i32>(frag.xy) * cell;
    let last = vec2<i32>(g.params.zw) - 1;
    var sum = vec3<f32>(0.0);
    for (var y = 0; y < cell; y++) {
        for (var x = 0; x < cell; x++) {
            let c = textureLoad(picture, min(corner + vec2<i32>(x, y), last), 0);
            let top = max(c.r, max(c.g, c.b));
            sum += c.rgb * c.a * max(top - g.bloom.y, 0.0) / max(top * (1.0 - g.bloom.y), 1e-3);
        }
    }
    return vec4<f32>(sum / f32(cell * cell), 1.0);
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
    let at = (q + 0.5) / (4.0 * g.post[3].w) - 0.5;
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

/// A pixel of the small picture as it is shown, with all the damage, but before noise and dithering. The colour is
/// ready for the screen, and can be brighter than white.
fn shown(px: vec2<f32>) -> vec3<f32> {
    let res = g.params.zw;
    var p = px;
    let t = g.cam.w;

    let roll = g.post[1].y;
    if roll > 0.0 { p.y = (p.y + floor(roll * res.y)) % res.y; }

    let unit = g.post[3].w;
    let tear = g.post[0].z;
    if tear > 0.0 {
        let tick = floor(t * 12.0);
        let band = floor(p.y / (9.0 * unit));
        if hash(vec2<f32>(band, tick)) < tear * 0.35 {
            p.x += floor((hash(vec2<f32>(tick, band + 7.0)) - 0.5) * 60.0 * tear) * unit;
        }
        let block = floor(p / (vec2<f32>(24.0, 12.0) * unit));
        if hash(block + tick * 1.7) < tear * 0.05 {
            p += floor((vec2<f32>(hash(block + 3.0), hash(block + 9.0)) - 0.5) * 80.0) * unit;
        }
    }
    var block_size = floor(g.post[0].w);
    if block_size > 1.0 {
        block_size *= unit;
        p = floor(p / block_size) * block_size;
    }

    let split = floor(g.post[0].x * 5.0 + 0.5) * unit;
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

    return pow(max(c * g.post[3].y, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));
}

// What filters can use, also those of your own. Positions are in pixels of the small picture, and can be between two.

/// The picture at a place, as it would be on the screen without a filter. Each value goes from 0 to 1.
fn picture_at(p: vec2<f32>) -> vec3<f32> {
    return clamp(shown(clamp(floor(p), vec2<f32>(0.0), g.params.zw - 1.0)), vec3<f32>(0.0), vec3<f32>(1.0));
}

/// 1 where text and the rest of the interface cover the picture, and 0 where there is none.
fn interface_at(p: vec2<f32>) -> f32 {
    return 1.0 - textureLoad(picture, vec2<i32>(clamp(p, vec2<f32>(0.0), g.params.zw - 1.0)), 0).a;
}

/// Width and height of the small picture.
fn picture_size() -> vec2<f32> { return g.params.zw; }

/// How many pixels of the screen are as wide as one of the small picture.
fn screen_scale() -> f32 { return g.post[3].z; }

/// What `set_time` was given.
fn seconds() -> f32 { return g.cam.w; }

/// What `set_filter_size` was given, or `normal` if it was not used. A finer picture has more pixels in the same size.
fn size_or(normal: f32) -> f32 { return select(normal, g.look[0].z, g.look[0].z > 0.0) * g.post[3].w; }

/// What `set_filter_values` was given.
fn values() -> vec4<f32> { return g.look[1]; }

/// How bright a colour looks, from 0 to 1.
fn brightness(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.3, 0.55, 0.15)); }

/// How much the brightness changes at a place: to the right, and downwards.
fn slope_at(p: vec2<f32>) -> vec2<f32> {
    let right = brightness(picture_at(p + vec2<f32>(1.0, 0.0))) - brightness(picture_at(p - vec2<f32>(1.0, 0.0)));
    let down = brightness(picture_at(p + vec2<f32>(0.0, 1.0))) - brightness(picture_at(p - vec2<f32>(0.0, 1.0)));
    return vec2<f32>(right, down);
}

/// From 0 to 1, how much of an edge there is, but not around text.
fn outline(p: vec2<f32>) -> f32 {
    let text = max(max(interface_at(p + vec2<f32>(1.0, 0.0)), interface_at(p - vec2<f32>(1.0, 0.0))),
        max(interface_at(p + vec2<f32>(0.0, 1.0)), interface_at(p - vec2<f32>(0.0, 1.0))));
    return smoothstep(0.10, 0.35, length(slope_at(p))) * step(text, 0.1);
}

/// Letters of 5 x 6 dots, one bit for each. 1 to 16 have more and more ink, and the last four are lines.
fn letter(n: i32) -> u32 {
    switch n {
        case 1: { return 0x00400000u; } // .
        case 2: { return 0x00400080u; } // :
        case 3: { return 0x0004D800u; } // ~
        case 4: { return 0x00023880u; } // +
        case 5: { return 0x00E21804u; } // i
        case 6: { return 0x22A22A20u; } // x
        case 7: { return 0x004ABAA4u; } // *
        case 8: { return 0x00E8C62Eu; } // o
        case 9: { return 0x0164D926u; } // &
        case 10: { return 0x019D1173u; } // %
        case 11: { return 0x00E8BA2Eu; } // 8
        case 12: { return 0x01E8FA0Eu; } // a
        case 13: { return 0x00E9D72Eu; } // 0
        case 14: { return 0x00E0F7AEu; } // @
        case 15: { return 0x00AFABEAu; } // #
        case 16: { return 0x231AD7FBu; } // M
        case 17: { return 0x08421084u; } // |
        case 18: { return 0x00007C00u; } // -
        case 19: { return 0x02221110u; } // /
        case 20: { return 0x20821041u; } // backslash
        default: { return 0u; }
    }
}

fn ascii(at: vec2<f32>) -> vec3<f32> {
    let scale = screen_scale();
    // Every dot of a letter has the same whole number of pixels on the screen, or they would be ragged.
    let dot_size = max(1.0, floor(scale * size_or(6.0) / 8.0 + 0.5));
    let cell = vec2<f32>(6.0, 8.0) * dot_size;
    let on_screen = floor(at * scale);
    let corner = floor(on_screen / cell) * cell;
    let i = vec2<i32>((on_screen - corner) / dot_size);

    let step = cell / scale / vec2<f32>(2.0, 3.0);
    let first = corner / scale + step * 0.5;
    var sum = vec3<f32>(0.0);
    var slope = vec2<f32>(0.0);
    for (var y = 0; y < 3; y++) {
        for (var x = 0; x < 2; x++) {
            let c = picture_at(first + step * vec2<f32>(f32(x), f32(y)));
            sum += c / 6.0;
            slope += brightness(c) * vec2<f32>(f32(x * 2 - 1) / 3.0, f32(y - 1) / 2.0);
        }
    }
    let top = max(sum.r, max(sum.g, sum.b));
    var n = clamp(i32(floor(pow(top, 1.15) * 19.0 - 0.6)), 0, 16);
    // Clear edges get a line that runs along them. Up is less than zero.
    if length(slope) > 0.22 {
        let s = abs(slope);
        if s.x > s.y * 2.2 { n = 17; } else if s.y > s.x * 2.2 { n = 18; } else if slope.x * slope.y > 0.0 { n = 19; } else { n = 20; }
    }
    var ink = 0.0;
    if i.x < 5 && i.y >= 1 && i.y < 7 { ink = f32((letter(n) >> u32((i.y - 1) * 5 + i.x)) & 1u); }
    // The letters say how bright it is, so their colour does so only in part.
    let color = sum / max(top, 0.02) * (0.35 + 0.75 * sqrt(top));
    return mix(sum * 0.24, color, ink);
}

/// One colour of ink, printed in dots that get larger where it is darker.
fn printed(at: vec2<f32>, angle: f32, size: f32, ink: vec3<f32>) -> f32 {
    let turn = mat2x2<f32>(cos(angle), sin(angle), -sin(angle), cos(angle));
    let q = turn * at / size;
    let middle = floor(q) + 0.5;
    // Paper is brighter than a screen, so dark pictures need less ink.
    let amount = 1.0 - pow(dot(picture_at(transpose(turn) * middle * size), ink), 0.6);
    let radius = sqrt(clamp(amount, 0.0, 1.0)) * 0.68;
    let soft = 0.5 / (size * screen_scale());
    return smoothstep(radius + soft, radius - soft, distance(q, middle)) * step(0.03, amount);
}

fn dots(at: vec2<f32>) -> vec3<f32> {
    let size = max(size_or(3.0), 1.0);
    var c = vec3<f32>(0.98, 0.96, 0.90);
    c *= mix(vec3<f32>(1.0), vec3<f32>(0.05, 0.66, 0.90), printed(at, 0.26, size, vec3<f32>(1.0, 0.0, 0.0)));
    c *= mix(vec3<f32>(1.0), vec3<f32>(0.90, 0.10, 0.50), printed(at, 1.31, size, vec3<f32>(0.0, 1.0, 0.0)));
    c *= mix(vec3<f32>(1.0), vec3<f32>(1.0, 0.88, 0.10), printed(at, 0.0, size, vec3<f32>(0.0, 0.0, 1.0)));
    return c;
}

fn handheld(at: vec2<f32>) -> vec3<f32> {
    // Text would be lost in large pixels.
    let size = select(max(floor(size_or(2.0)), 1.0), 1.0, interface_at(at) > 0.3);
    let cell = floor(at / size);
    let light = pow(brightness(picture_at((cell + 0.5) * size)), 0.85) * 1.2 - 0.09;
    let shade = i32(clamp(floor(light * 3.0 + bayer(vec2<u32>(cell))), 0.0, 3.0));
    var c = vec3<f32>(0.06, 0.22, 0.10);
    if shade == 1 { c = vec3<f32>(0.19, 0.38, 0.19); }
    if shade == 2 { c = vec3<f32>(0.50, 0.62, 0.14); }
    if shade == 3 { c = vec3<f32>(0.74, 0.80, 0.26); }
    // Gaps between the pixels, as on a small screen without a lamp.
    let edge = fract(at / size) * size * screen_scale();
    if min(edge.x, edge.y) < 1.0 && size * screen_scale() > 3.5 { c = mix(c, vec3<f32>(0.62, 0.70, 0.24), 0.22); }
    return c;
}

fn tube(at: vec2<f32>) -> vec3<f32> {
    let res = picture_size();
    // The glass bulges, and more so at its corners.
    var q = at / res * 2.0 - 1.0;
    q *= 1.0 + 0.045 * q.yx * q.yx;
    let away = max(abs(q.x), abs(q.y));
    if away >= 1.0 { return vec3<f32>(0.0); }
    let p = (q * 0.5 + 0.5) * res;
    var c = picture_at(p);
    // Bright lines are thicker.
    let row = abs(fract(p.y) - 0.5) * 2.0;
    c *= 1.0 - (0.75 - 0.45 * brightness(c)) * row * row;
    // Red, green and blue stripes.
    let stripe = u32(at.x * screen_scale()) % 3u;
    c *= select(vec3<f32>(0.78), vec3<f32>(1.28), vec3<bool>(stripe == 0u, stripe == 1u, stripe == 2u));
    let round = (1.0 - q.x * q.x) * (1.0 - q.y * q.y);
    return c * 1.22 * clamp(pow(round * 14.0, 0.35), 0.0, 1.0);
}

fn blueprint(at: vec2<f32>) -> vec3<f32> {
    let p = floor(at);
    let line = outline(p);
    let size = max(floor(size_or(16.0)), 2.0);
    let small = min(p.x % size, p.y % size) < 0.5;
    let large = min(p.x % (size * 5.0), p.y % (size * 5.0)) < 0.5;
    let grid = select(select(0.0, 0.07, small), 0.16, large);
    let paper = vec3<f32>(0.05, 0.17, 0.42) + brightness(picture_at(p)) * vec3<f32>(0.07, 0.16, 0.22);
    return mix(paper + grid, vec3<f32>(0.90, 0.96, 1.0), line);
}

/// Strokes in one direction. `dark` from 0 to 1 is how thick they are.
fn strokes(at: vec2<f32>, way: vec2<f32>, size: f32, dark: f32) -> f32 {
    let along = dot(at, vec2<f32>(-way.y, way.x));
    // Nobody draws a straight line.
    let across = dot(at, way) + sin(along * 0.11 + floor(dot(at, way) / size) * 2.4) * 0.35;
    let from_middle = abs(fract(across / size) - 0.5) * 2.0;
    return smoothstep(dark + 0.18, dark - 0.18, from_middle) * step(0.01, dark);
}

fn pencil(at: vec2<f32>) -> vec3<f32> {
    let size = max(size_or(3.0), 1.0);
    let dark = 1.0 - pow(brightness(picture_at(at)), 0.75);
    var ink = strokes(at, vec2<f32>(0.71, 0.71), size, clamp(dark * 1.5 - 0.45, 0.0, 0.8)) * 0.52;
    ink = max(ink, strokes(at, vec2<f32>(0.77, -0.64), size, clamp(dark * 1.8 - 1.0, 0.0, 0.8)) * 0.72);
    ink = max(ink, strokes(at, vec2<f32>(0.10, 0.99), size, clamp(dark * 2.4 - 1.75, 0.0, 0.7)) * 0.80);
    ink = max(ink, outline(at) * 0.92);
    let grain = (hash(floor(at * screen_scale() * 0.5)) - 0.5) * 0.05;
    return mix(vec3<f32>(0.95, 0.93, 0.87) + grain, vec3<f32>(0.16, 0.16, 0.20), ink * (0.92 + grain * 3.0));
}

fn heat(at: vec2<f32>) -> vec3<f32> {
    let h = pow(brightness(picture_at(at)), 0.85) * 5.0;
    var c = mix(vec3<f32>(0.02, 0.0, 0.10), vec3<f32>(0.20, 0.03, 0.55), clamp(h, 0.0, 1.0));
    c = mix(c, vec3<f32>(0.75, 0.08, 0.50), clamp(h - 1.0, 0.0, 1.0));
    c = mix(c, vec3<f32>(0.98, 0.38, 0.10), clamp(h - 2.0, 0.0, 1.0));
    c = mix(c, vec3<f32>(1.0, 0.82, 0.15), clamp(h - 3.0, 0.0, 1.0));
    return mix(c, vec3<f32>(1.0, 1.0, 0.90), clamp(h - 4.0, 0.0, 1.0));
}

/// `at` is where on the small picture, and `color` is what is there. The numbers are those of `Filter`.
fn filtered(at: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    var c = color;
    // Text has to stay readable.
    var keep = interface_at(at);
    switch i32(g.look[0].x) {
        case 1: { c = ascii(at); }
        case 2: { c = dots(at); }
        case 3: { c = handheld(at); keep = 0.0; }
        case 4: { c = tube(at); keep = 0.0; }
        case 5: { c = blueprint(at); }
        case 6: { c = pencil(at); }
        case 7: { c = heat(at); }
        default: { c = effect(at, color); keep = 0.0; }
    }
    c = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return mix(c, color, max(keep, 1.0 - g.look[0].y));
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let scale = g.post[3].z;
    let px = floor(frag.xy / scale);
    let t = g.cam.w;
    var s = shown(px);
    if g.look[0].x > 0.5 { s = filtered(frag.xy / scale, clamp(s, vec3<f32>(0.0), vec3<f32>(1.0))); }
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
