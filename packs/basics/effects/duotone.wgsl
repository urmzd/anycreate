fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let light = smoothstep(0.02, 0.95, luma(c.rgb / max(c.a, 1e-4)));
  return vec4f(mix(c.rgb, mix(P.dark.rgb, P.bright.rgb, light) * c.a, clamp(P.amount, 0.0, 1.0)), c.a);
}
