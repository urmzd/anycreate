fn bright(uv: vec2f) -> vec4f {
  let c = src(uv);
  return c * smoothstep(P.threshold, min(P.threshold + 0.35, 1.01), luma(c.rgb));
}
fn effect(uv: vec2f) -> vec4f {
  if F.pass_ < 0.5 {
    let steps = 32.0;
    var sum = bright(uv);
    var weight = 1.0;
    for (var i = 1.0; i <= steps; i += 1.0) {
      let d = i / steps;
      let w = exp(-d * d * 4.5);
      let o = px(vec2f(d * P.radius, 0.0));
      sum += (bright(uv + o) + bright(uv - o)) * w;
      weight += 2.0 * w;
    }
    return sum / weight;
  }
  if F.pass_ < 1.5 { return gaussian(uv, vec2f(0.0, 1.0), P.radius); }
  let c = original(uv);
  let g = clamp(src(uv) * P.strength * P.amount * 1.6, vec4f(0.0), vec4f(1.0));
  return vec4f(c.rgb + g.rgb - c.rgb * g.rgb, clamp(c.a + g.a * (1.0 - c.a), 0.0, 1.0));
}
