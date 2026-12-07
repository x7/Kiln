pub const BLOCK_VS: &str = r#"#version 300 es
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec3 aTex;
layout(location = 3) in vec4 aNormAo;

uniform mat4 uViewProj;
uniform float uTime;

out vec2 vUv;
flat out float vLayer;
flat out int vFlags;
out vec3 vNormal;
out float vAo;
out vec3 vWorld;

void main() {
  vec3 p = aPos;
  int flags = int(aTex.z + 0.5);
  if((flags & 1) != 0) {
    p.y += sin(uTime * 1.6 + p.x * 1.3 + p.z * 0.9) * 0.03;
  }

  float rustle = float((flags & 8) != 0) * 0.035;
  float sway = float((flags & 16) != 0) * (1.0 - aUv.y) * 0.1;
  float hang = float((flags & 32) != 0) * aUv.y * 0.1;
  vec2 gust = vec2(sin(uTime * 1.3 + p.x * 0.6 + p.y * 0.4), cos(uTime * 1.1 + p.z * 0.7 + p.y * 0.3));
  p.xz += gust * (rustle + sway + hang);

  vUv = aUv;
  if((flags & 2) != 0) {
    vUv.y -= uTime * 1.4;
  }

  vLayer = aTex.x + mod(floor(uTime * 12.0), max(aTex.y, 1.0));
  vFlags = flags;
  vNormal = aNormAo.xyz;
  vAo = aNormAo.w;
  vWorld = p;
  gl_Position = uViewProj * vec4(p, 1.0);
}"#;

pub const BLOCK_FS: &str = r#"#version 300 es
precision highp float;
precision highp sampler2DArray;

uniform sampler2DArray uTex;
uniform vec3 uCam;
uniform vec3 uSunDir;
uniform vec3 uLight;
uniform vec3 uAmbient;
uniform vec3 uFog;
uniform float uFogDensity;
uniform float uFloor;
uniform float uAlpha;

in vec2 vUv;
flat in float vLayer;
flat in int vFlags;
in vec3 vNormal;
in float vAo;
in vec3 vWorld;

out vec4 outColor;

void main() {
  vec4 c = texture(uTex, vec3(vUv, vLayer));
  if(c.a < 0.35) {
    discard;
  }

  vec3 n = normalize(vNormal);
  float sun = max(dot(n, normalize(uSunDir)), 0.0);
  float hemi = 0.8 + 0.2 * n.y;
  vec3 lit = c.rgb * (uAmbient * hemi * 0.85 + uLight * sun * 0.75) * vAo;
  float glow = float((vFlags & 4) != 0);
  lit = mix(lit, c.rgb * 1.2, glow);

  float dist = length(vWorld - uCam);
  float fog = 1.0 - exp(-pow(dist * uFogDensity, 2.0));
  float sink = smoothstep(uFloor + 6.0, uFloor - 8.0, vWorld.y) * 0.75;
  lit = mix(lit, uFog, clamp(max(fog, sink), 0.0, 1.0));

  outColor = vec4(lit, uAlpha);
}"#;

pub const SKY_VS: &str = r#"#version 300 es
out vec2 vNdc;

void main() {
  vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
  vNdc = p * 2.0 - 1.0;
  gl_Position = vec4(vNdc, 0.9999, 1.0);
}"#;

pub const SKY_FS: &str = r#"#version 300 es
precision highp float;

uniform mat4 uInvViewProj;
uniform vec3 uCam;
uniform float uTime;
uniform vec3 uTop;
uniform vec3 uHorizon;
uniform vec3 uBelow;
uniform vec3 uSunDir;
uniform vec3 uSun;
uniform float uSunSize;
uniform float uMoon;
uniform float uStars;
uniform float uAurora;

in vec2 vNdc;
out vec4 outColor;

float hash2(vec2 p) {
  return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453);
}

float hash3(vec3 p) {
  return fract(sin(dot(p, vec3(127.1, 311.7, 74.7))) * 43758.5453);
}

float noise(vec2 p) {
  vec2 i = floor(p);
  vec2 f = fract(p);
  f = f * f * (3.0 - 2.0 * f);
  float a = mix(hash2(i), hash2(i + vec2(1.0, 0.0)), f.x);
  float b = mix(hash2(i + vec2(0.0, 1.0)), hash2(i + vec2(1.0, 1.0)), f.x);

  return mix(a, b, f.y);
}

vec3 gradient(vec3 d) {
  vec3 col = mix(uHorizon, uTop, smoothstep(0.0, 0.6, d.y));

  return mix(col, uBelow, smoothstep(0.02, -0.4, d.y));
}

vec3 sunDisc(vec3 col, vec3 d) {
  vec3 s = normalize(uSunDir);
  float facing = dot(d, s);
  col += uSun * (pow(max(facing, 0.0), 6.0) * 0.18 + pow(max(facing, 0.0), 60.0) * 0.35);

  vec3 right = normalize(cross(s, vec3(0.0, 1.0, 0.0)));
  vec3 up = cross(right, s);
  vec2 q = vec2(dot(d, right), dot(d, up)) / max(facing, 0.001);
  float inside = step(max(abs(q.x), abs(q.y)), uSunSize) * step(0.0, facing);
  float crater = step(0.6, hash2(floor(q / uSunSize * 4.0 + 7.0))) * uMoon * 0.18;

  return mix(col, uSun * (1.15 - crater), inside);
}

float stars(vec3 d) {
  vec3 cell = floor(d * 170.0);
  float r = hash3(cell);
  float twinkle = 0.55 + 0.45 * sin(uTime * 1.7 + r * 90.0);

  return step(1.0 - 0.012 * uStars, r) * twinkle * smoothstep(-0.02, 0.2, d.y);
}

vec3 aurora(vec3 d) {
  vec2 h = normalize(d.xz);
  vec3 acc = vec3(0.0);
  for(int i = 0; i < 3; i++) {
    float fi = float(i);
    float center = 0.07 + fi * 0.04 + (noise(h * 2.2 + vec2(uTime * 0.04, fi * 3.7)) - 0.5) * 0.09;
    float f = d.y - center;
    float band = mix(exp(-pow(f * 70.0, 2.0)), exp(-f * 16.0), step(0.0, f));
    float rays = 0.35 + 0.65 * noise(h * 46.0 + vec2(uTime * 0.25, fi * 9.1));
    vec3 tint = mix(vec3(0.2, 1.0, 0.6), vec3(0.6, 0.35, 1.0), fi / 2.0);
    acc += tint * band * rays * 0.32;
  }

  return acc * smoothstep(0.0, 0.05, d.y) * uAurora;
}

void main() {
  vec4 far = uInvViewProj * vec4(vNdc, 1.0, 1.0);
  vec3 d = normalize(far.xyz / far.w - uCam);

  vec3 col = gradient(d);
  col += vec3(0.9, 0.92, 1.0) * stars(d);
  col += aurora(d);
  col = sunDisc(col, d);

  outColor = vec4(col, 1.0);
}"#;

pub const PART_VS: &str = r#"#version 300 es
layout(location = 0) in vec4 aSeed;

uniform mat4 uViewProj;
uniform float uTime;
uniform float uMode;
uniform float uSpeed;
uniform float uSway;
uniform float uSize;
uniform float uViewH;
uniform float uSpan;
uniform float uHeight;
uniform float uGrow;
uniform vec3 uOrigin;
uniform vec3 uColorA;
uniform vec3 uColorB;

out vec3 vColor;
out float vAlpha;

void main() {
  float t = uTime * uSpeed * (0.6 + aSeed.w * 0.8) + aSeed.z * uHeight;
  float y = mod(t, uHeight);
  y = mix(y, uHeight - y, step(0.5, uMode) * step(uMode, 1.5));
  float rise = y / uHeight;

  vec3 p = uOrigin + vec3((aSeed.x * 2.0 - 1.0) * uSpan, y, (aSeed.y * 2.0 - 1.0) * uSpan);
  float spread = 1.0 + rise * uGrow * 1.5;
  p.x += sin(uTime * 0.7 + aSeed.z * 40.0) * uSway * spread;
  p.z += cos(uTime * 0.6 + aSeed.w * 40.0) * uSway * spread;

  float hover = step(1.5, uMode) * step(uMode, 2.5);
  vec3 still = vec3(p.x, uOrigin.y + 4.0 + aSeed.z * (uHeight - 8.0) + sin(uTime * 0.9 + aSeed.x * 50.0) * 0.8, p.z);
  p = mix(p, still, hover);

  float drift = step(2.5, uMode);
  float dx = mod(uTime * uSpeed * (0.6 + aSeed.w) + aSeed.x * uSpan * 2.0, uSpan * 2.0) - uSpan;
  vec3 wind = vec3(uOrigin.x + dx, uOrigin.y + 6.0 + aSeed.z * (uHeight - 14.0) + sin(uTime + aSeed.y * 30.0) * 0.5, p.z);
  p = mix(p, wind, drift);

  float fade = smoothstep(0.0, 0.1, rise) * smoothstep(1.0, 0.9 - uGrow * 0.4, rise);
  float edgeFade = smoothstep(uSpan, uSpan * 0.82, abs(dx));
  vAlpha = mix(mix(fade, 0.45 + 0.55 * sin(uTime * 2.5 + aSeed.x * 60.0), hover), edgeFade, drift);
  vColor = mix(uColorA, uColorB, aSeed.w);

  gl_Position = uViewProj * vec4(p, 1.0);
  gl_PointSize = uSize * (0.6 + aSeed.w * 0.8) * (1.0 + rise * uGrow) * uViewH / gl_Position.w;
}"#;

pub const PART_FS: &str = r#"#version 300 es
precision highp float;

uniform float uOpacity;

in vec3 vColor;
in float vAlpha;
out vec4 outColor;

void main() {
  outColor = vec4(vColor, clamp(vAlpha, 0.0, 1.0) * uOpacity);
}"#;

pub const HALO_VS: &str = r#"#version 300 es
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec3 aColor;
layout(location = 2) in float aSize;

uniform mat4 uViewProj;
uniform float uViewH;
uniform float uTime;

out vec3 vColor;
out float vFlicker;

void main() {
  float phase = aPos.x * 3.1 + aPos.y * 1.7 + aPos.z * 2.3;
  vFlicker = 0.85 + 0.1 * sin(uTime * 3.0 + phase) + 0.05 * sin(uTime * 7.3 + phase * 2.0);
  vColor = aColor;
  gl_Position = uViewProj * vec4(aPos, 1.0);
  gl_PointSize = aSize * uViewH / gl_Position.w;
}"#;

pub const HALO_FS: &str = r#"#version 300 es
precision highp float;

uniform float uStrength;

in vec3 vColor;
in float vFlicker;
out vec4 outColor;

void main() {
  float d = length(gl_PointCoord - 0.5) * 2.0;
  float a = pow(max(1.0 - d, 0.0), 2.2) * vFlicker * uStrength;
  outColor = vec4(vColor * a, a);
}"#;

pub const ENTITY_VS: &str = r#"#version 300 es
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec2 aUv;
layout(location = 2) in vec3 aNormal;
layout(location = 3) in vec3 aTint;
layout(location = 4) in vec2 aGlowAlpha;

uniform mat4 uViewProj;

out vec2 vUv;
out vec3 vNormal;
out vec3 vTint;
out vec2 vGlowAlpha;
out vec3 vWorld;

void main() {
  vUv = aUv;
  vNormal = aNormal;
  vTint = aTint;
  vGlowAlpha = aGlowAlpha;
  vWorld = aPos;
  gl_Position = uViewProj * vec4(aPos, 1.0);
}"#;

pub const ENTITY_FS: &str = r#"#version 300 es
precision highp float;

uniform sampler2D uTex;
uniform vec3 uCam;
uniform vec3 uSunDir;
uniform vec3 uLight;
uniform vec3 uAmbient;
uniform vec3 uFog;
uniform float uFogDensity;
uniform float uCutoff;

in vec2 vUv;
in vec3 vNormal;
in vec3 vTint;
in vec2 vGlowAlpha;
in vec3 vWorld;

out vec4 outColor;

void main() {
  vec4 c = texture(uTex, vUv);
  if(c.a < uCutoff) {
    discard;
  }

  vec3 n = normalize(vNormal);
  n *= sign(dot(n, uCam - vWorld) + 0.0001);
  float sun = max(dot(n, normalize(uSunDir)), 0.0);
  float hemi = 0.8 + 0.2 * n.y;
  vec3 base = c.rgb * vTint;
  vec3 lit = base * (uAmbient * hemi * 0.85 + uLight * sun * 0.75);
  lit = mix(lit, base * 1.15, vGlowAlpha.x);

  float dist = length(vWorld - uCam);
  float fog = 1.0 - exp(-pow(dist * uFogDensity, 2.0));
  lit = mix(lit, uFog, clamp(fog, 0.0, 1.0) * (1.0 - vGlowAlpha.x * 0.5));

  outColor = vec4(lit, c.a * vGlowAlpha.y);
}"#;

pub const CLOUD_VS: &str = r#"#version 300 es
layout(location = 0) in vec3 aPos;
layout(location = 1) in vec2 aCell;
layout(location = 2) in vec3 aNormal;

uniform mat4 uViewProj;
uniform float uTime;
uniform float uHeight;
uniform float uScale;
uniform float uDrift;
uniform float uSpan;

out vec3 vWorld;
out vec3 vNormal;
out float vEdge;

void main() {
  float x = mod(aCell.x + uTime * uDrift / uScale + uSpan, 2.0 * uSpan) - uSpan;
  vec2 cell = vec2(x, aCell.y);
  vec3 p = vec3((cell.x + aPos.x) * uScale, uHeight + aPos.y * uScale, (cell.y + aPos.z) * uScale);

  vWorld = p;
  vNormal = aNormal;
  vEdge = 1.0 - smoothstep(uSpan * 0.55, uSpan * 0.95, length(cell));
  gl_Position = uViewProj * vec4(p, 1.0);
}"#;

pub const CLOUD_FS: &str = r#"#version 300 es
precision highp float;

uniform vec3 uCam;
uniform vec3 uCloud;
uniform vec3 uFog;
uniform float uFogDensity;
uniform float uAlpha;

in vec3 vWorld;
in vec3 vNormal;
in float vEdge;

out vec4 outColor;

void main() {
  vec3 n = normalize(vNormal);
  float shade = mix(mix(0.8, 0.9, abs(n.x)), mix(0.7, 1.0, step(0.0, n.y)), abs(n.y));
  vec3 c = uCloud * shade;

  float dist = length(vWorld - uCam);
  float fog = 1.0 - exp(-pow(dist * uFogDensity, 2.0));
  c = mix(c, uFog, clamp(fog, 0.0, 1.0) * 0.6);

  outColor = vec4(c, uAlpha * vEdge);
}"#;
