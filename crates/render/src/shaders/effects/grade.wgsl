fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let a = max(c.a, 1e-4);
  let start = c.rgb / a;
  var v = mix(vec3f(luma(start)), start, P.saturation);
  v = (v - P.pivot) * P.contrast + P.pivot;
  v = v * P.brightness + vec3f(0.12, 0.02, -0.12) * P.warmth;
  v = clamp(v, vec3f(0.0), vec3f(1.0));
  let one = clamp(P.tint.rgb - luma(P.tint.rgb) + luma(v), vec3f(0.0), vec3f(1.0)); // the tint keeps the light of the picture
  v = mix(v, one, P.tintAmount * P.tint.a);
  return vec4f(mix(start, v, clamp(P.amount, 0.0, 1.0)) * c.a, c.a);
}
