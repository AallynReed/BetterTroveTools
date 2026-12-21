// The offscreen picture over the stage's backdrop (scene.rs `backdrop`), into iced's pass.

struct Blit {
    size: vec2<f32>,
    linear_out: f32,
    solid: f32,
    colour: vec4<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> b: Blit;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: Out;
    o.clip = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    return o;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let p = i.uv * b.size;
    let c = vec2<f32>(0.5, 0.4) * b.size;
    let far = max(c, b.size - c);
    let t = clamp(length(p - c) / max(length(far), 1.0) / 0.78, 0.0, 1.0);
    let bg = mix(vec3<f32>((30.0 + (18.0 - 30.0) * t) / 255.0), b.colour.rgb, b.solid);
    let px = vec2<i32>(clamp(p, vec2<f32>(0.0), b.size - 1.0));
    let fg = textureLoad(picture, px, 0);
    var rgb = fg.rgb + bg * (1.0 - fg.a);
    if (b.linear_out > 0.5) {
        rgb = to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
