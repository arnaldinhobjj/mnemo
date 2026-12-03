// Final pass: studio background, filmic tone mapping of the HDR scene, and selection outlines.

struct Params {
    texel: vec4<f32>, // xy = 1 / size, z = 1 if the target is sRGB, w = unused
};

@group(0) @binding(0) var hdr: texture_2d<f32>;
@group(0) @binding(1) var mask: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var<uniform> u: Params;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
    let scene = textureSampleLevel(hdr, samp, i.uv, 0.0);

    // Background: soft vertical gradient with a gentle vignette (linear values).
    let top = vec3<f32>(0.05, 0.055, 0.068);
    let bottom = vec3<f32>(0.012, 0.013, 0.017);
    var bg = mix(top, bottom, smoothstep(0.0, 1.0, i.uv.y));
    let vig = 1.0 - 0.35 * pow(length((i.uv - 0.5) * vec2<f32>(1.2, 1.0)), 2.0);
    bg *= vig;

    let a = scene.a;
    let lit = aces(scene.rgb / max(a, 1e-4) * 0.9);
    var c = mix(bg, lit, a);

    // Outline: draw where a neighbour is selected/hovered but this pixel is not.
    let m0 = textureSampleLevel(mask, samp, i.uv, 0.0).r;
    var mmax = 0.0;
    for (var k = 0; k < 12; k++) {
        let ang = f32(k) * 0.5235988;
        let off = vec2<f32>(cos(ang), sin(ang)) * u.texel.xy * 2.5;
        mmax = max(mmax, textureSampleLevel(mask, samp, i.uv + off, 0.0).r);
    }
    let edge = clamp((mmax - m0) * 2.5, 0.0, 1.0);
    let outline = select(vec3<f32>(1.0, 0.72, 0.2), vec3<f32>(0.25, 0.65, 1.0), mmax > 0.75);
    c = mix(c, outline, edge);

    if (u.texel.z < 0.5) {
        c = pow(c, vec3<f32>(1.0 / 2.2)); // non-sRGB target: encode manually
    }
    return vec4<f32>(c, 1.0);
}
