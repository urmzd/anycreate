fn effect(uv: vec2f) -> vec4f {
  let c = src(uv);
  let cell = floor(uv * F.film / max(P.size, F.pixel));
  let jump = vec2f(random(F.frame) * 911.0, random(F.frame + 17.0) * 577.0);
  let n = random2(cell + jump) + random2(cell + jump + 71.7) + random2(cell + jump + 131.3) - 1.5; // close to a bell curve
  return vec4f(c.rgb + n * 1.7 * P.strength * P.amount / 255.0 * c.a, c.a);
}
