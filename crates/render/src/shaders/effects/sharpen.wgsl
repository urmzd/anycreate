fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let o = px(vec2f(max(1.5, F.pixel)));
  let around = (src(uv + vec2f(o.x, 0.0)) + src(uv - vec2f(o.x, 0.0)) + src(uv + vec2f(0.0, o.y)) + src(uv - vec2f(0.0, o.y))) * 0.25;
  return vec4f(clamp(c.rgb + (c.rgb - around.rgb) * P.strength * P.amount * 2.0, vec3f(0.0), vec3f(c.a)), c.a);
}
