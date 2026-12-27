fn effect(uv: vec2f) -> vec4f {
  let d = turn(P.angle) * P.distance * P.amount;
  let start = random2(uv * F.film) - 0.5;
  var sum = vec4f(0.0);
  for (var i = 0.0; i < 32.0; i += 1.0) { sum += src(uv + px(d * ((i + 0.5 + start) / 32.0 - 0.5))); }
  return sum / 32.0;
}
