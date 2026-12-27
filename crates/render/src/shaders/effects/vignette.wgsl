fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let d = (uv - P.center) * 2.0;
  let k = smoothstep(0.0, 1.0, clamp(dot(d * d, vec2f(0.55, 0.75)) - P.size, 0.0, 1.0));
  return vec4f(mix(c.rgb, P.color.rgb * c.a, clamp(k * P.strength * P.amount * 1.25, 0.0, 1.0) * P.color.a), c.a);
}
