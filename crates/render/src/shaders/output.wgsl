// The last step: the finished picture for the screen, or as Y and UV for a video encoder (BT.709, video range).
@group(0) @binding(0) var samp: sampler;
@group(0) @binding(1) var picture: texture_2d<f32>;
struct Out { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  let c = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Out(vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0), c);
}
fn dither(p: vec2f) -> f32 { return fract(52.9829189 * fract(dot(p, vec2f(0.06711056, 0.00583715)))) - 0.5; } // hides steps in soft gradients
fn rgb(uv: vec2f) -> vec3f { return clamp(textureSampleLevel(picture, samp, uv, 0.0).rgb, vec3f(0.0), vec3f(1.0)); }
@fragment fn screen(v: Out) -> @location(0) vec4f { return vec4f(rgb(v.uv) + dither(v.clip.xy) / 255.0, 1.0); }
@fragment fn luma(v: Out) -> @location(0) vec4f {
  let y = dot(rgb(v.uv), vec3f(0.2126, 0.7152, 0.0722));
  return vec4f((16.0 + 219.0 * y + dither(v.clip.xy)) / 255.0, 0.0, 0.0, 1.0);
}
@fragment fn chroma(v: Out) -> @location(0) vec4f {
  let c = rgb(v.uv);
  let y = dot(c, vec3f(0.2126, 0.7152, 0.0722));
  return vec4f((128.0 + 224.0 * vec2f((c.b - y) / 1.8556, (c.r - y) / 1.5748)) / 255.0, 0.0, 1.0);
}
