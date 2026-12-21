// voxel_mesh.js's VERT and FRAG; light.rs is the CPU copy.

struct Globals {
    proj: mat4x4<f32>,
    view: mat4x4<f32>,
    sun: vec4<f32>,
};

struct Part {
    model_view: mat4x4<f32>,
    normal: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var brdf_map: texture_2d<f32>;
@group(0) @binding(2) var brdf_sampler: sampler;
@group(1) @binding(0) var<uniform> part: Part;

const SUN: f32 = 0.66;
const SUN_SPEC: f32 = 0.85;
const AMBIENT: f32 = 0.36;

const NORMALS = array<vec3<f32>, 6>(
    vec3<f32>(1.0, 0.0, 0.0),
    vec3<f32>(-1.0, 0.0, 0.0),
    vec3<f32>(0.0, 1.0, 0.0),
    vec3<f32>(0.0, -1.0, 0.0),
    vec3<f32>(0.0, 0.0, 1.0),
    vec3<f32>(0.0, 0.0, -1.0),
);

struct In {
    @location(0) pos: vec3<f32>,
    @location(1) rgba: vec4<f32>,
    @location(2) info: vec4<u32>,
};

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) col: vec4<f32>,
    @location(1) nor: vec3<f32>,
    @location(2) eye: vec3<f32>,
    @location(3) @interpolate(flat) info: vec4<u32>,
};

@vertex
fn vs(v: In) -> Out {
    var o: Out;
    let mv = part.model_view * vec4<f32>(v.pos, 1.0);
    o.clip = g.proj * mv;
    o.col = v.rgba;
    o.nor = (part.normal * vec4<f32>(NORMALS[v.info.x], 0.0)).xyz;
    o.eye = -mv.xyz;
    o.info = v.info;
    return o;
}

fn brdf(tile: f32, n: vec3<f32>, l: vec3<f32>, e: vec3<f32>) -> vec3<f32> {
    let sel = floor(tile + 0.01);
    let bias = tile - sel;
    let cell = vec2<f32>(sel - 4.0 * floor(sel / 4.0), step((tile + 0.01) / 4.0, 1.0));
    let h = normalize(e + l);
    let tx = vec2<f32>(
        clamp((dot(n, h) / (1.0 - bias)) - bias / (1.0 - bias), 0.0078125, 0.9921875),
        clamp(dot(l, h), 0.00390625, 0.99609375),
    );
    return textureSampleLevel(brdf_map, brdf_sampler, (cell + tx) * vec2<f32>(0.25, 0.5), 0.0).rgb
        * clamp(dot(n, l) * 2.0 + 1.0, 0.0, 1.0) * 1.5;
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let n = normalize(i.nor);
    let e = normalize(i.eye);
    if (dot(n, e) < 0.0) {
        discard;
    }
    let l = g.sun.xyz;
    let spec = brdf(f32(i.info.y), n, l, e) * SUN_SPEC;
    let lighting = SUN * pow(max(dot(n, l) * 0.7 + 0.3, 0.0), 0.65) + spec + AMBIENT;
    let glow = f32(i.info.z & 1u);
    let lit = i.col.rgb * mix(lighting, vec3<f32>(1.2), glow);
    return vec4<f32>(lit, max(max(spec.r, spec.g), max(i.col.a, spec.b)));
}

struct LineIn {
    @location(0) pos: vec3<f32>,
    @location(1) rgba: vec4<f32>,
};

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) rgba: vec4<f32>,
};

@vertex
fn line_vs(v: LineIn) -> LineOut {
    var o: LineOut;
    o.clip = g.proj * g.view * vec4<f32>(v.pos, 1.0);
    o.rgba = v.rgba;
    return o;
}

@fragment
fn line_fs(i: LineOut) -> @location(0) vec4<f32> {
    return i.rgba;
}
