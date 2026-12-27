fn effect(uv: vec2f) -> vec4f {
  return src((uv - P.center) / max(1.0 + P.size * P.amount, 0.01) + P.center);
}
