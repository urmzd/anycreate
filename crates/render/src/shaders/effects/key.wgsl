fn hue(c: vec3f) -> vec2f { let y = luma(c); return vec2f(c.b - y, c.r - y); }
fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let v = c.rgb / max(c.a, 1e-4);
  let d = length(hue(v) - hue(P.color.rgb)) + abs(luma(v) - luma(P.color.rgb)) * 0.25;
  let show = mix(1.0, smoothstep(P.tolerance, P.tolerance + max(P.softness, 0.001), d), clamp(P.amount, 0.0, 1.0));
  // take the last of the colour out of the edges
  let spill = max(dot(v - luma(v), normalize(P.color.rgb - luma(P.color.rgb) + 1e-5)), 0.0) * (1.0 - smoothstep(P.tolerance, P.tolerance * 2.5 + 0.1, d));
  let clean = v - normalize(P.color.rgb - luma(P.color.rgb) + 1e-5) * spill;
  return vec4f(clamp(clean, vec3f(0.0), vec3f(1.0)) * c.a * show, c.a * show);
}
