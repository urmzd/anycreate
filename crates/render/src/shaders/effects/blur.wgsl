fn effect(uv: vec2f) -> vec4f {
  return gaussian(uv, select(vec2f(0.0, 1.0), vec2f(1.0, 0.0), F.pass_ < 0.5), P.radius * P.amount);
}
