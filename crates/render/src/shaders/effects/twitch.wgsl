fn effect(uv: vec2f) -> vec4f {
  let k = P.amount;
  let n = F.frame * 7.3;
  let y = uv.y * F.film.y;
  var at = uv;
  for (var q = 0.0; q < 9.0; q += 1.0) { // torn strips
    let top = random(F.frame * 3.7 + q * 1.9) * F.film.y;
    if y >= top && y < top + 24.0 + random(q + F.frame) * 150.0 { at.x -= (random(n + q + 5.0) * 2.0 - 1.0) * P.tear * k / F.film.x; }
  }
  var c = src(at);
  let o = px(vec2f((0.4 + 0.6 * random(n + 1.0)) * P.split, (random(n + 2.0) * 2.0 - 1.0) * 24.0) * k);
  for (var s = -1.0; s <= 1.0; s += 2.0) { // two ghosts, in the chosen colour
    let g = src(at + vec2f(o.x * s, o.y));
    let light = g.rgb * P.color.rgb * 0.9 * k;
    c = vec4f(c.rgb + light - c.rgb * light, max(c.a, g.a * k));
  }
  return c;
}
