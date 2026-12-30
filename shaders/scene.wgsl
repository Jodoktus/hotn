// World, characters, viewmodel, particles and interface all go through this one shader.
// The look is deliberate: vertices snap to the pixel grid and textures warp a little.

struct Globals {
    view_proj: mat4x4<f32>,
    gun_proj: mat4x4<f32>,
    cam: vec4<f32>,       // xyz, time
    fog: vec4<f32>,       // rgb
    params: vec4<f32>,    // fog start, fog end, width, height
    virus: vec4<f32>,     // how broken the level is, wobble, texture warp, light count
    spread: vec4<f32>,    // circle count, soft edge, settled snow
    circles: array<vec4<f32>, 8>, // x, z, radius
    refuge: vec4<f32>,
    light_pos: array<vec4<f32>, 24>, // xyz, radius
    light_col: array<vec4<f32>, 24>,
    post: array<vec4<f32>, 4>,
    sun_proj: mat4x4<f32>,    // world to shadow map
    sun: vec4<f32>,           // direction towards the sun, how dark its shadows are
    mirror_proj: mat4x4<f32>, // view_proj of the mirrored world
    mirror: vec4<f32>,        // plane: normal, offset
    shine: vec4<f32>,         // how much the mirror shows, shadow map texel in metres, puddles, ripple
    light_dir: array<vec4<f32>, 24>, // where a spotlight points, cosine of its half angle. Zero for all round
    gloss: vec4<f32>,         // how much lights care about facing, highlights, their sharpness
    bloom: vec4<f32>,         // strength, brightness where it starts
    look: array<vec4<f32>, 2>,
    pool_proj: mat4x4<f32>,   // view_proj of the world mirrored at the top of a liquid
    pool: vec4<f32>,          // height of that, 1 if it is on
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var atlas: texture_2d_array<f32>;
@group(0) @binding(4) var shadow_map: texture_depth_2d;
@group(0) @binding(5) var mirrored: texture_2d<f32>;
@group(0) @binding(9) var pooled: texture_2d<f32>;

const LAYER_MASK: u32 = 1023u;
const GUN: u32 = 1024u;      // drawn with the gun camera
const UI: u32 = 2048u;       // position is in pixels
const GLOW: u32 = 4096u;     // texture alpha times colour alpha is glow, not transparency
const EMISSIVE: u32 = 8192u; // ignores dynamic light, shows further through fog
const WORLD: u32 = 16384u;   // the virus can overwrite it
const SOFT: u32 = 32768u;    // alpha is blended
const SKY: u32 = 65536u;     // no fog
const MIRROR: u32 = 131072u; // reflects where it lies on the mirror plane
const LIQUID: u32 = 262144u; // the skin of a liquid, with its normal in uv
const REFLECTS: u32 = 20u;  // from this bit on, eight of them say how much a liquid reflects

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tex: u32,
    @location(3) color: vec4<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(linear) uv_affine: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world: vec3<f32>,
    @location(4) @interpolate(flat) tex: u32,
    @location(5) snow: f32,
    @location(6) normal: vec3<f32>,
}

// The level mesh holds the clean and the ruined city at once.
struct LevelIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) tex: u32,
    @location(3) color: vec4<f32>,  // light, and when it changes
    @location(4) color2: vec4<f32>, // light after the change, open to snow (1) and falls (2)
    @location(5) life: vec2<f32>,   // when it appears and when it breaks away
}

@vertex
fn vs_level(v: LevelIn) -> Out {
    return on_screen(place_level(v, g.view_proj));
}

@vertex
fn vs_level_mirror(v: LevelIn) -> Out {
    return on_screen(place_level(v, g.mirror_proj));
}

@vertex
fn vs_level_shadow(v: LevelIn) -> Out {
    return on_screen(to_sun(place_level(v, g.view_proj), gone(v)));
}

fn gone(v: LevelIn) -> bool {
    return g.virus.x < v.life.x || g.virus.x >= v.life.y;
}

fn place_level(v: LevelIn, proj: mat4x4<f32>) -> Out {
    let level = g.virus.x;
    let t = smoothstep(v.color.w - 0.08, v.color.w + 0.08, level);
    var i = In(v.pos, v.uv, v.tex, vec4<f32>(mix(v.color.rgb, v.color2.rgb, t), 1.0));
    let falls = v.color2.w > 1.5;
    if falls {
        // Loose bricks drop just before they are gone. Everything else is swapped in place, and
        // must not move, or the sky would show through.
        let sink = clamp(1.0 - (v.life.y - level) / 0.005, 0.0, 1.0);
        i.pos.y -= sink * sink * 2.5;
    }
    var o = place(i, true, proj);
    o.snow = v.color2.w - select(0.0, 2.0, falls);
    if gone(v) {
        o.clip = vec4<f32>(0.0, 0.0, -2.0, 1.0);
    }
    return o;
}

@vertex
fn vs(v: In) -> Out {
    return on_screen(place(v, false, g.view_proj));
}

@vertex
fn vs_mirror(v: In) -> Out {
    return on_screen(place(v, false, g.mirror_proj));
}

@vertex
fn vs_shadow(v: In) -> Out {
    return on_screen(to_sun(place(v, false, g.view_proj), false));
}

/// The last step for every corner. `build.rs` puts another one here for browsers, where up is up.
fn on_screen(v: Out) -> Out { return v; }

/// Moves a corner to where the sun sees it. The wobble is left out, here and when the shadow is looked up.
fn to_sun(v: Out, hidden: bool) -> Out {
    var o = v;
    o.clip = g.sun_proj * vec4<f32>(v.world, 1.0);
    if hidden || (v.tex & SKY) != 0u { o.clip = vec4<f32>(0.0, 0.0, -2.0, 1.0); }
    return o;
}

fn place(v: In, level: bool, proj: mat4x4<f32>) -> Out {
    var o: Out;
    o.uv = v.uv;
    o.uv_affine = v.uv;
    o.color = v.color;
    o.tex = v.tex;
    o.world = v.pos;
    o.snow = 0.0;
    o.normal = vec3<f32>(0.0);
    if (v.tex & LIQUID) != 0u {
        o.normal = unpack(v.uv);
        o.uv = vec2<f32>(0.5);
        o.uv_affine = o.uv;
    }
    let res = g.params.zw;
    if (v.tex & UI) != 0u {
        o.clip = vec4<f32>(v.pos.xy / res * 2.0 - 1.0, 0.0, 1.0);
        return o;
    }
    var p = v.pos;
    if (v.tex & GUN) != 0u {
        o.clip = g.gun_proj * vec4<f32>(p, 1.0);
        o.world = g.cam.xyz;
    } else {
        if level && g.virus.y > 0.0 {
            // Corrupted physics: the world tilts and leans around you like a ship. The movement is
            // linear in the position, so faces that touch stay together, and what you stand on
            // stays where it looks.
            let t = g.cam.w;
            let away = p - g.cam.xyz;
            p.y += dot(away.xz, vec2<f32>(sin(t * 1.3), cos(t * 0.9))) * g.virus.y * 0.035;
            p.x += away.y * sin(t * 1.1) * g.virus.y * 0.04;
        }
        o.clip = proj * vec4<f32>(p, 1.0);
    }
    // Old consoles rounded corners to whole pixels. The level does not, because its large and small
    // faces meet without shared corners, and gaps would open between them.
    if o.clip.w > 0.05 && !level {
        let half = res * 0.5;
        let snapped = floor(o.clip.xy / o.clip.w * half + 0.5) / half;
        o.clip = vec4<f32>(snapped * o.clip.w, o.clip.zw);
    }
    return o;
}

/// Undoes `pack` in liquid.rs.
fn unpack(uv: vec2<f32>) -> vec3<f32> {
    let y = 1.0 - abs(uv.x) - abs(uv.y);
    let turn = max(-y, 0.0);
    return normalize(vec3<f32>(uv.x - select(-turn, turn, uv.x >= 0.0), y, uv.y - select(-turn, turn, uv.y >= 0.0)));
}

/// Water, slime and lava. Dark and clear from above, and bright where it is seen from the side.
fn liquid(i: Out, eye: vec3<f32>) -> vec4<f32> {
    let view = normalize(eye - i.world);
    let normal = normalize(i.normal + vec3<f32>(0.0, 1e-6, 0.0));
    let facing = dot(normal, view);
    // The far side of a splash would show through the near one.
    if facing < -0.15 { discard; }
    let rim = pow(1.0 - clamp(facing, 0.0, 1.0), 3.0);
    var col = i.color.rgb;
    var alpha = i.color.a;
    if (i.tex & EMISSIVE) != 0u {
        // Lava is hottest where it is deep, and gets a dark crust that drifts along.
        let p = i.world * 5.0;
        let t = g.cam.w * 0.5;
        let crust = sin(p.x + sin(p.z * 1.3 + t) * 1.5) + sin(p.z * 1.1 + sin(p.x * 0.9 - t) * 1.7) + sin(p.y * 1.5 + t);
        col *= mix(1.15, 0.30, smoothstep(0.3, 1.7, crust) * 0.85) * (1.0 - 0.35 * rim);
        alpha = max(alpha, rim);
    } else {
        var glint = vec3<f32>(0.0);
        var add = vec3<f32>(0.0);
        if g.sun.w > 0.0 {
            let lit = 1.0 - shadow(i.world, normal);
            col *= mix(1.0 - g.sun.w, 1.0, lit);
            glint += vec3<f32>(1.0, 0.95, 0.85) * lit * pow(max(dot(normal, normalize(g.sun.xyz + view)), 0.0), 90.0) * 1.6;
        }
        for (var k = 0; k < i32(g.virus.w); k++) {
            let l = g.light_pos[k];
            let d = distance(l.xyz, i.world);
            let f = clamp(1.0 - d / l.w, 0.0, 1.0);
            if f <= 0.0 { continue; }
            var light = g.light_col[k].rgb * f * f;
            let to_light = (l.xyz - i.world) / max(d, 1e-4);
            let spot = g.light_dir[k];
            if any(spot.xyz != vec3<f32>(0.0)) {
                light *= smoothstep(spot.w, mix(spot.w, 1.0, 0.35), -dot(to_light, spot.xyz));
            }
            // Light also comes through from behind.
            add += light * (0.35 + 0.65 * max(dot(normal, to_light), 0.0));
            glint += light * pow(max(dot(normal, normalize(to_light + view)), 0.0), 60.0);
        }
        col += i.color.rgb * add;
        // The sky, or whatever is far away, shows at the rims.
        let sky = g.fog.rgb * 1.3 + col * 0.8 + 0.04;
        col = mix(col, sky, rim * 0.75) + glint;
        alpha = clamp(alpha + (1.0 - alpha) * rim * 0.8 + max(glint.r, max(glint.g, glint.b)), 0.0, 1.0);
    }
    let far = distance(i.world, eye);
    var fog = clamp((far - g.params.x) / max(g.params.y - g.params.x, 0.01), 0.0, 1.0);
    if (i.tex & EMISSIVE) != 0u { fog *= 0.55; }
    return vec4<f32>(min(mix(col, g.fog.rgb, fog), vec3<f32>(4.0)), alpha);
}

/// Puts what a liquid reflects on top of its colour.
fn reflecting(i: Out, c: vec4<f32>) -> vec4<f32> {
    let strength = f32((i.tex >> REFLECTS) & 255u) / 255.0;
    if strength <= 0.0 || g.pool.y <= 0.0 { return c; }
    let away = g.cam.xyz - i.world;
    let far = length(away);
    let view = away / max(far, 1e-4);
    let skin = normalize(i.normal + vec3<f32>(0.0, 1e-6, 0.0));
    // The skin is made of drops, so it is bumpier than a real one.
    let normal = normalize(mix(vec3<f32>(0.0, 1.0, 0.0), skin, 0.35));
    var ray = reflect(-view, normal);
    ray.y = max(ray.y, 0.02);
    // Where the ray ends is not known. On calm water that makes no difference, and on waves the picture bends
    // as if everything were this far away.
    let clip = g.pool_proj * vec4<f32>(i.world + ray * 2.5, 1.0);
    if clip.w < 0.05 { return c; }
    let size = g.params.zw;
    let at = clamp((clip.xy / clip.w * 0.5 + 0.5) * size, vec2<f32>(0.0), size - 1.0);
    let seen = textureLoad(pooled, vec2<i32>(at), 0).rgb;
    // More at a slant, and nothing on the sides of a jet, because what those show is behind the camera.
    let slant = pow(1.0 - clamp(dot(normal, view), 0.0, 1.0), 3.0);
    let fog = clamp((far - g.params.x) / max(g.params.y - g.params.x, 0.01), 0.0, 1.0);
    let k = strength * (0.3 + 0.7 * slant) * smoothstep(0.2, 0.7, skin.y) * (1.0 - fog);
    // The reflection hides what is under the liquid, too.
    let alpha = 1.0 - (1.0 - c.a) * (1.0 - k);
    return vec4<f32>((c.rgb * c.a * (1.0 - k) + seen * k) / max(alpha, 1e-3), alpha);
}

fn hash3(p: vec3<f32>) -> f32 {
    var q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

/// How much of a surface point the fallen snow covers. It gathers in blobs of whole texels.
fn snow_on(p: vec3<f32>, up: f32, open: f32) -> f32 {
    let lies = g.spread.z * clamp(open * 1.6 - 0.3, 0.0, 1.0) * smoothstep(0.35, 0.8, up);
    let c = floor(p.xz * 12.0);
    let grain = hash3(vec3<f32>(c, 3.0));
    let q = c / 14.0;
    let i = floor(q);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), q - i);
    let blob = mix(
        mix(hash3(vec3<f32>(i, 9.0)), hash3(vec3<f32>(i + vec2<f32>(1.0, 0.0), 9.0)), f.x),
        mix(hash3(vec3<f32>(i + vec2<f32>(0.0, 1.0), 9.0)), hash3(vec3<f32>(i + 1.0, 9.0)), f.x), f.y);
    return step(blob * 0.7 + grain * 0.3 + 0.04, lies * 0.92) * (0.88 + 0.12 * grain);
}

fn corruption(p: vec3<f32>) -> f32 {
    var c = 0.0;
    for (var k = 0; k < i32(g.spread.x); k++) {
        let q = g.circles[k];
        c = max(c, clamp((q.z - distance(p.xz, q.xy)) / g.spread.y, 0.0, 1.0));
    }
    // A place that the infection does not enter: x, z, radius, strength.
    let r = g.refuge;
    return c * (1.0 - r.w * clamp((r.z - distance(p.xz, r.xy)) / 6.0 + 1.0, 0.0, 1.0));
}

/// How much of the sun is blocked at a point, 0 to 1. `n` points away from the surface.
fn shadow(p: vec3<f32>, n: vec3<f32>) -> f32 {
    // Faces turned away from the sun are already dark.
    let faces = smoothstep(0.0, 0.2, dot(n, g.sun.xyz));
    if faces <= 0.0 { return 0.0; }
    // Looking a little above the surface keeps it from shading itself.
    let c = g.sun_proj * vec4<f32>(p + n * g.shine.y * 2.0, 1.0);
    let size = vec2<f32>(textureDimensions(shadow_map));
    let at = (c.xy * 0.5 + 0.5) * size;
    if c.z >= 1.0 || any(at < vec2<f32>(1.0)) || any(at >= size - 1.0) { return 0.0; }
    var blocked = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            blocked += select(0.0, 1.0, textureLoad(shadow_map, vec2<i32>(at) + vec2<i32>(x, y), 0) < c.z);
        }
    }
    return blocked / 9.0 * faces;
}

@fragment
fn fs_shadow(i: Out) {
    let texel = textureSample(atlas, samp, i.uv, i32(i.tex & LAYER_MASK));
    if texel.a < 0.5 && (i.tex & GLOW) == 0u { discard; }
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    var c = shade(i, g.cam.xyz, 1.0);
    if (i.tex & LIQUID) != 0u { return reflecting(i, c); }
    if (i.tex & MIRROR) != 0u && g.shine.x > 0.0 && abs(dot(g.mirror.xyz, i.world) + g.mirror.w) < 0.03 {
        var strength = g.shine.x;
        var at = vec2<i32>(i.clip.xy);
        if g.shine.z > 0.0 {
            // Water stands in patches. Between them the ground is only damp, and fallen snow hides both.
            var wet = puddle(i.world.xz);
            if i.snow > 0.0 { wet *= 1.0 - step(0.01, snow_on(i.world, 1.0, i.snow)); }
            strength *= mix(0.15, 1.0, wet);
            c = vec4<f32>(c.rgb * (1.0 - 0.4 * wet), c.a);
        }
        if g.shine.w > 0.0 {
            // Rings and wind: the picture in the water trembles sideways by a few pixels.
            let p = floor(i.world.xz * 6.0);
            let wave = sin(p.y * 1.7 + g.cam.w * 2.3) + sin(p.x * 1.1 - g.cam.w * 1.6);
            at.x = clamp(at.x + i32(round(wave * g.shine.w)), 0, i32(g.params.z) - 1);
        }
        // The mirrored world was drawn from the same camera, so its picture lines up with this one.
        let seen = textureLoad(mirrored, at, 0).rgb;
        let slant = 1.0 - abs(dot(normalize(g.cam.xyz - i.world), g.mirror.xyz));
        c = vec4<f32>(mix(c.rgb, seen, clamp(strength * (0.4 + 0.6 * slant * slant), 0.0, 1.0)), c.a);
    }
    return c;
}

/// 1 where there is a puddle, 0 where there is none, in squares of whole texels.
fn puddle(xz: vec2<f32>) -> f32 {
    let q = floor(xz * 8.0) / 8.0 / 2.6;
    let i = floor(q);
    let f = smoothstep(vec2<f32>(0.0), vec2<f32>(1.0), q - i);
    let n = mix(
        mix(hash3(vec3<f32>(i, 17.0)), hash3(vec3<f32>(i + vec2<f32>(1.0, 0.0), 17.0)), f.x),
        mix(hash3(vec3<f32>(i + vec2<f32>(0.0, 1.0), 17.0)), hash3(vec3<f32>(i + 1.0, 17.0)), f.x), f.y);
    return smoothstep(0.0, 0.08, n - (1.0 - g.shine.z));
}

@fragment
fn fs_mirror(i: Out) -> @location(0) vec4<f32> {
    // Light travels by way of the mirror, so distances count from the camera's own reflection.
    let above = dot(g.mirror.xyz, g.cam.xyz) + g.mirror.w;
    let c = shade(i, g.cam.xyz - 2.0 * above * g.mirror.xyz, -1.0);
    // Only what is in front of the mirror shows in it.
    if (i.tex & SKY) == 0u && dot(g.mirror.xyz, i.world) + g.mirror.w < 0.01 { discard; }
    return c;
}

/// Colour of a point seen from `eye`. `side` is -1 in the mirrored picture, where left and right are swapped.
fn shade(i: Out, eye: vec3<f32>, side: f32) -> vec4<f32> {
    // The warped position can be nonsense on faces that run far out of the picture, so without warp
    // it must not be touched at all.
    var uv = i.uv;
    if g.virus.z > 0.0 { uv = mix(i.uv, i.uv_affine, g.virus.z); }
    var texel = textureSample(atlas, samp, uv, i32(i.tex & LAYER_MASK));
    let dx = dpdx(i.world) * side;
    let dy = dpdy(i.world);

    if (i.tex & LIQUID) != 0u { return liquid(i, eye); }

    if (i.tex & UI) != 0u {
        let a = texel.a * i.color.a;
        if a < 0.02 { discard; }
        return vec4<f32>(texel.rgb * i.color.rgb, a);
    }

    if g.spread.z > 0.0 && i.snow > 0.0 && (i.tex & (EMISSIVE | GLOW)) == 0u {
        let up = -normalize(cross(dx, dy) + vec3<f32>(0.0, 1e-9, 0.0)).y;
        let s = snow_on(i.world, up, i.snow);
        texel = vec4<f32>(mix(texel.rgb, vec3<f32>(0.62, 0.69, 0.80) * s, step(0.01, s)), texel.a);
    }

    var alpha = i.color.a;
    var col = texel.rgb * i.color.rgb;
    if (i.tex & GLOW) != 0u {
        col = mix(col, texel.rgb * 1.6, clamp(texel.a * i.color.a, 0.0, 1.0));
        alpha = 1.0;
    } else if (i.tex & SOFT) != 0u {
        alpha *= texel.a;
        if alpha < 0.02 { discard; }
    } else if texel.a < 0.5 {
        discard;
    }

    if g.sun.w > 0.0 && (i.tex & (EMISSIVE | GUN | SKY)) == 0u {
        let n = -normalize(cross(dx, dy) + vec3<f32>(0.0, 1e-9, 0.0));
        col *= 1.0 - g.sun.w * shadow(i.world, n);
    }

    if (i.tex & EMISSIVE) == 0u {
        var add = vec3<f32>(0.0);
        var shiny = vec3<f32>(0.0);
        // Smoke has no side that faces anything, and the gun's place in the world is not known.
        let shaped = (g.gloss.x > 0.0 || g.gloss.y > 0.0) && (i.tex & (SOFT | GUN)) == 0u;
        var normal = vec3<f32>(0.0);
        var view = vec3<f32>(0.0);
        if shaped {
            normal = -normalize(cross(dx, dy) + vec3<f32>(0.0, 1e-9, 0.0));
            view = normalize(eye - i.world);
        }
        let n = i32(g.virus.w);
        for (var k = 0; k < n; k++) {
            let l = g.light_pos[k];
            let d = distance(l.xyz, i.world);
            let f = clamp(1.0 - d / l.w, 0.0, 1.0);
            if f <= 0.0 { continue; }
            var light = g.light_col[k].rgb * f * f;
            let to_light = (l.xyz - i.world) / max(d, 1e-4);
            let spot = g.light_dir[k];
            if any(spot.xyz != vec3<f32>(0.0)) {
                light *= smoothstep(spot.w, mix(spot.w, 1.0, 0.35), -dot(to_light, spot.xyz));
            }
            if shaped {
                let facing = max(dot(normal, to_light), 0.0);
                let glint = pow(max(dot(normal, normalize(to_light + view)), 0.0), g.gloss.z);
                shiny += light * glint * g.gloss.y * step(1e-4, facing);
                light *= mix(1.0, facing, g.gloss.x);
            }
            add += light;
        }
        // Dark texels are rough, so they shine less.
        col += texel.rgb * add + shiny * (0.25 + 0.75 * texel.rgb);
    }

    // The infection: patches of the world are replaced by a chessboard, more as it spreads.
    var ill = 0.0;
    if (i.tex & WORLD) != 0u { ill = corruption(i.world); }
    if ill > 0.0 {
        let normal = normalize(cross(dx, dy) + vec3<f32>(0.0, 1e-9, 0.0));
        let inside = i.world - normal * 0.02;
        let cell = floor(inside * 0.5);
        let h = hash3(cell + 71.0);
        let tick = floor(g.cam.w * 3.0);
        let flicker = hash3(cell + tick) * 0.05 * step(h, ill * 0.5 + 0.03);
        if h < ill * 0.15 + flicker {
            let sq = floor(inside * 2.0);
            let sq_odd = abs(sq.x + sq.y + sq.z) % 2.0;
            let lum = dot(i.color.rgb, vec3<f32>(0.3, 0.5, 0.2));
            let scan = 0.75 + 0.25 * step(0.5, fract(inside.y * 8.0 + inside.x * 8.0 - g.cam.w));
            // Far away the squares would only shimmer, so they fade into each other.
            let calm = clamp((distance(i.world, eye) - 18.0) / 30.0, 0.0, 0.8);
            let odd = mix(sq_odd, 0.3, calm);
            let board = mix(vec3<f32>(0.004, 0.010, 0.008), vec3<f32>(0.26, 0.33, 0.24), odd);
            let glow = vec3<f32>(0.02, 0.20, 0.07) * odd * scan * (0.25 + 0.75 * hash3(sq + tick));
            col = board * (lum * 1.4 + 0.04) + glow;
        }
    }

    if (i.tex & (GUN | SKY)) == 0u {
        let d = distance(i.world, eye);
        var f = clamp((d - g.params.x) / max(g.params.y - g.params.x, 0.01), 0.0, 1.0);
        if (i.tex & EMISSIVE) != 0u { f *= 0.55; }
        if (i.tex & SOFT) != 0u {
            alpha *= 1.0 - f;
        } else {
            col = mix(col, g.fog.rgb, f);
        }
    }
    return vec4<f32>(min(col, vec3<f32>(4.0)), alpha);
}
