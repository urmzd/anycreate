// Draws one layer as a box: a picture, one colour, a shape or a gradient. Every length is in film pixels.
struct Box {
  film: vec2f,       // size of the film
  position: vec2f,   // where the anchor sits
  anchor: vec2f,     // in pixels inside the box
  scale: vec2f,
  rect: vec4f,       // the part of the box to draw: x, y, width, height
  uv: vec4f,         // the part of the picture to show: x, y, width, height
  size: vec2f,       // size of the box
  turn: vec2f,       // cos, sin
  kind: u32,         // 0 picture, 1 box, 2 ellipse, 3 linear gradient, 4 radial gradient, 5 letters
  mask: u32,         // 0 none, 1 ellipse, 2 rect, 3 matte
  invert: u32,
  stops: u32,
  opacity: f32,
  radius: f32,
  stroke: f32,
  pixel: f32,        // one output pixel, in film pixels
  mask_place: vec4f, // middle x, y, width, height
  mask_edge: vec2f,  // radius, feather
  center: vec2f,
  colors: array<vec4f, 4>,
};
@group(0) @binding(0) var<uniform> B: Box;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var picture: texture_2d<f32>;
@group(0) @binding(3) var matte: texture_2d<f32>;

struct Out { @builtin(position) clip: vec4f, @location(0) local: vec2f, @location(1) film: vec2f };

@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
  let corner = vec2f(f32(i & 1u), f32(i >> 1u));
  let local = B.rect.xy + corner * B.rect.zw;
  let p = (local - B.anchor) * B.scale;
  let at = B.position + vec2f(p.x * B.turn.x - p.y * B.turn.y, p.x * B.turn.y + p.y * B.turn.x);
  var o: Out;
  o.clip = vec4f(at.x / B.film.x * 2.0 - 1.0, 1.0 - at.y / B.film.y * 2.0, 0.0, 1.0);
  o.local = local;
  o.film = at;
  return o;
}

fn round_box(p: vec2f, half: vec2f, r: f32) -> f32 {
  let q = abs(p) - half + r;
  return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}
fn oval(p: vec2f, half: vec2f) -> f32 { // close to the true distance near the edge
  let h = max(half, vec2f(0.001));
  let k = length(p / h);
  let g = length(p / (h * h));
  return select(k * (k - 1.0) / max(g, 1e-6), -min(h.x, h.y), k < 1e-4);
}

@fragment fn fs(v: Out) -> @location(0) vec4f {
  let half = B.size * 0.5;
  let p = v.local - half;
  let uv = B.uv.xy + (v.local - B.rect.xy) / max(B.rect.zw, vec2f(0.001)) * B.uv.zw;
  let edge = B.pixel / max(min(abs(B.scale.x), abs(B.scale.y)), 0.001);
  var c = vec4f(0.0); // colour with its alpha already in it
  switch B.kind {
    case 0u: { c = textureSample(picture, samp, uv); }
    case 5u: { let a = textureSample(picture, samp, uv); c = select(vec4f(B.colors[0].rgb, 1.0) * B.colors[0].a * a.a, a * B.colors[0].a, B.stops == 1u); }
    case 1u, 2u: {
      var d: f32;
      if B.kind == 1u { d = round_box(p, half, min(B.radius, min(half.x, half.y))); } else { d = oval(p, half); }
      if B.stroke > 0.0 { d = max(d, -d - B.stroke); }
      let whole = B.kind == 1u && B.radius <= 0.0 && B.stroke <= 0.0; // a plain box keeps its hard edge
      let k = select(clamp(0.5 - d / edge, 0.0, 1.0), 1.0, whole);
      c = vec4f(B.colors[0].rgb, 1.0) * B.colors[0].a * k;
    }
    default: {
      var k: f32;
      if B.kind == 3u {
        let dir = B.center;
        k = dot(p, dir) / max(abs(dir.x) * B.size.x + abs(dir.y) * B.size.y, 0.001) + 0.5;
      } else {
        k = length((v.local - B.center * B.size) / max(half, vec2f(0.001)));
      }
      let last = f32(B.stops - 1u);
      let at = clamp(k, 0.0, 1.0) * last;
      let i = min(u32(at), B.stops - 2u);
      let m = mix(B.colors[i], B.colors[i + 1u], at - f32(i));
      c = vec4f(m.rgb, 1.0) * m.a;
    }
  }
  var show = 1.0;
  if B.mask == 3u {
    let m = textureSample(matte, samp, uv);
    show = dot(m.rgb, vec3f(0.299, 0.587, 0.114));
  } else if B.mask > 0u {
    let q = v.film - B.mask_place.xy;
    let h = B.mask_place.zw * 0.5;
    var d: f32;
    if B.mask == 2u { d = round_box(q, h, min(B.mask_edge.x, min(h.x, h.y))); } else { d = oval(q, h); }
    let soft = max(B.mask_edge.y, B.pixel);
    show = 1.0 - smoothstep(-soft, soft, d);
    if B.mask_edge.y <= 0.0 { show = clamp(0.5 - d / B.pixel, 0.0, 1.0); }
  }
  if B.invert == 1u { show = 1.0 - show; }
  return c * B.opacity * show;
}
