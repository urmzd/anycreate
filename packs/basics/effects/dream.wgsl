// Pass 1 and 2 blur the picture. Pass 3 lays the blur over it as light.
fn effect(uv: vec2f) -> vec4f {
  if F.pass_ < 0.5 { return gaussian(uv, vec2f(1.0, 0.0), P.radius); }
  if F.pass_ < 1.5 { return gaussian(uv, vec2f(0.0, 1.0), P.radius); }
  let c = original(uv);
  let soft = src(uv);
  let light = c.rgb + soft.rgb - c.rgb * soft.rgb;
  return vec4f(mix(c.rgb, mix(light, soft.rgb, 0.35), P.strength * P.amount), max(c.a, soft.a * P.strength * P.amount));
}
