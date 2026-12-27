// The start of every effect. An effect is one function: fn effect(uv: vec2f) -> vec4f
// src(uv) is the picture, F holds the frame, P holds the options of the effect.
struct Frame {
  film: vec2f,   // size of the film in pixels
  time: f32,     // film seconds
  local: f32,    // seconds since the layer started
  frame: f32,    // film frame
  pass_: f32,    // number of the pass, from 0
  pixel: f32,    // one output pixel, in film pixels
  pad: f32,
};
@group(0) @binding(0) var<uniform> F: Frame;
@group(0) @binding(1) var<uniform> raw: array<vec4f, 16>;
@group(0) @binding(2) var samp: sampler;
@group(0) @binding(3) var input: texture_2d<f32>;
@group(0) @binding(4) var before: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4f, @location(0) uv: vec2f };
@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  let c = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
  return Out(vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0), c);
}
fn src(uv: vec2f) -> vec4f { return textureSampleLevel(input, samp, uv, 0.0); }      // result of the last pass
fn original(uv: vec2f) -> vec4f { return textureSampleLevel(before, samp, uv, 0.0); } // picture before the first pass
fn px(v: vec2f) -> vec2f { return v / F.film; }                                       // film pixels to uv
fn luma(c: vec3f) -> f32 { return dot(c, vec3f(0.299, 0.587, 0.114)); }
fn random(n: f32) -> f32 { return fract(sin(n * 127.1 + 311.7) * 43758.547); }
fn random2(p: vec2f) -> f32 { var q = fract(vec3f(p.xyx) * 0.1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
fn wave(t: f32, seed: f32) -> f32 { let i = floor(t); let k = t - i; let s = k * k * (3.0 - 2.0 * k); return mix(random(i + seed), random(i + 1.0 + seed), s) * 2.0 - 1.0; }
fn turn(degrees: f32) -> vec2f { let r = radians(degrees); return vec2f(cos(r), sin(r)); }
fn gaussian(uv: vec2f, direction: vec2f, radius: f32) -> vec4f {
  let r = max(radius, 0.0);
  if r < F.pixel * 0.5 { return src(uv); }
  let steps = min(ceil(r / F.pixel), 40.0);
  var sum = src(uv);
  var weight = 1.0;
  for (var i = 1.0; i <= steps; i += 1.0) {
    let d = i / steps;
    let w = exp(-d * d * 4.5);
    let o = px(direction * d * r);
    sum += (src(uv + o) + src(uv - o)) * w;
    weight += 2.0 * w;
  }
  return sum / weight;
}
