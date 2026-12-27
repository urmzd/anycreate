// Lays one picture over another. Both have their alpha already in the colour.
struct Mix {
  film: vec2f,
  opacity: f32,
  mode: u32,     // 0 normal, 1 add, 2 multiply, 3 screen, 4 overlay, 5 color, 6 replace
  mask: u32,     // 0 none, 1 ellipse, 2 rect, 3 matte
  invert: u32,
  pixel: f32,
  pad: f32,
  place: vec4f,
  edge: vec4f,
};
@group(0) @binding(0) var<uniform> M: Mix;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var below: texture_2d<f32>;
@group(0) @binding(3) var above: texture_2d<f32>;
@group(0) @binding(4) var matte: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  let c = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Out(vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0), c);
}
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.299, 0.587, 0.114)); }
fn round_box(p: vec2f, half: vec2f, r: f32) -> f32 {
  let q = abs(p) - half + r;
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn oval(p: vec2f, half: vec2f) -> f32 {
  let h = max(half, vec2f(0.001));
  let k = length(p / h);
  let g = length(p / (h * h));
  return select(k * (k - 1.0) / max(g, 1e-6), -min(h.x, h.y), k < 1e-4);
}
@fragment fn fs(v: Out) -> @location(0) vec4f {
  let b = textureSampleLevel(below, samp, v.uv, 0.0);
  let a = textureSampleLevel(above, samp, v.uv, 0.0);
  var show = 1.0;
  if M.mask == 3u {
    show = luma(textureSampleLevel(matte, samp, v.uv, 0.0).rgb);
  } else if M.mask > 0u {
    let q = v.uv * M.film - M.place.xy;
    let h = M.place.zw * 0.5;
    var d: f32;
    if M.mask == 2u { d = round_box(q, h, min(M.edge.x, min(h.x, h.y))); } else { d = oval(q, h); }
    let soft = max(M.edge.y, M.pixel);
    show = 1.0 - smoothstep(-soft, soft, d);
  }
  if M.invert == 1u { show = 1.0 - show; }
  let k = M.opacity * show;
  if M.mode == 6u { return mix(b, a, k); }
  let s = a * k;
  if M.mode == 0u { return s + b * (1.0 - s.a); }
  if M.mode == 1u { return vec4f(s.rgb + b.rgb, clamp(s.a + b.a * (1.0 - s.a), 0.0, 1.0)); }
  let cb = b.rgb / max(b.a, 1e-4);
  let cs = a.rgb / max(a.a, 1e-4);
  var m: vec3f;
  switch M.mode {
    case 2u: { m = cb * cs; }
    case 3u: { m = cb + cs - cb * cs; }
    case 4u: { m = select(1.0 - 2.0 * (1.0 - cb) * (1.0 - cs), 2.0 * cb * cs, cb < vec3f(0.5)); }
    default: { m = clamp(cs - luma(cs) + luma(cb), vec3f(0.0), vec3f(1.0)); }
  }
  // where there is no picture below, the layer shows as it is
  let c = mix(cs, m, b.a);
  return vec4f(c * s.a + b.rgb * (1.0 - s.a), s.a + b.a * (1.0 - s.a));
}
