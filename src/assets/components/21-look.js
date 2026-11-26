/* ===== The film's look =====
   One finishing pass over the canvas picture, read from the document
   (settings.theme.look, set with set_theme {look}): the print tone, the
   grade, bloom and halation, the lens (colour fringe, barrel, vignette),
   a texture, grain, gate weave and a matte. It runs on the GPU (WebGL2), so a
   1080 x 1920 frame costs a few milliseconds. Drawings per second (hold) and
   the shutter (motion blur) change how the picture itself is drawn.
   Captions, titles and HTML scenes sit over the canvas and stay exact: type is
   never graded, grained or weaved. Every value is a function of the film's
   time only, so a frame is the same in the editor, the player and the MP4. */

/* A missing value is the one that changes nothing. */
const SW_LOOK_BASE = {
  tone: { lift: 0, knee: 1, contrast: 0, split: 0 },
  grade: { exposure: 0, contrast: 0, saturation: 0, warmth: 0 },
  bloom: { threshold: 0.8, intensity: 0, radius: 0.6, halation: 0 },
  lens: { chromatic: 0, distortion: 0, vignette: 0 },
  grain: { amount: 0, size: 1.4, hold: 1, chroma: 0 },
  texture: { kind: '', amount: 0 }
};
const SW_TEXTURE_KINDS = { paper: 1, scanlines: 2, halftone: 3 };

/* The document's look with every value filled in, or null without one. */
function swLookResolve(look) {
  if (!look || typeof look !== 'object') return null;
  const L = {};
  for (const g in SW_LOOK_BASE) L[g] = Object.assign({}, SW_LOOK_BASE[g], look[g] || {});
  L.weave = +look.weave || 0;
  L.hold = +look.hold || 0;
  L.matte = +look.matte || 0;
  const sh = look.shutter;
  L.shutter = sh && sh.samples >= 2 ? { angle: sh.angle || 180, samples: Math.round(sh.samples) } : null;
  return L;
}

/* Whether the look changes pixels at all (hold and shutter alone do not). */
function swLookFinishes(L) {
  const t = L.tone, g = L.grade, b = L.bloom, l = L.lens;
  return t.lift > 0 || t.knee < 1 || t.contrast > 0 || t.split !== 0 ||
    g.exposure !== 0 || g.contrast !== 0 || g.saturation !== 0 || g.warmth !== 0 ||
    b.intensity > 0 || b.halation > 0 || l.chromatic > 0 || l.distortion > 0 || l.vignette > 0 ||
    L.grain.amount > 0 || (SW_TEXTURE_KINDS[L.texture.kind] && L.texture.amount > 0) || L.weave > 0 || L.matte > 0;
}

/* The picture's own time: with hold, each drawing stays 1 / hold seconds. */
function swPictureTime(L, time) {
  return L && L.hold > 0 ? Math.floor(time * L.hold + 1e-6) / L.hold : time;
}

/* Smooth seeded noise, for the weave's slow drift. */
function swLookNoise(x) {
  const i = Math.floor(x), f = x - i, u = f * f * (3 - 2 * f);
  return hash01(i) * (1 - u) + hash01(i + 1) * u;
}

const SW_LOOK_VS = `#version 300 es
in vec2 p; out vec2 uv;
void main() { uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }`;

/* What is brighter than the threshold, four taps per pixel at a quarter size. */
const SW_LOOK_BRIGHT = `#version 300 es
precision highp float;
in vec2 uv; out vec4 o;
uniform sampler2D uSrc; uniform vec2 uTexel; uniform float uThreshold;
vec3 tap(vec2 q) {
  vec3 c = texture(uSrc, q).rgb;
  float w = clamp((max(c.r, max(c.g, c.b)) - uThreshold) / max(1.0 - uThreshold, 1e-3), 0.0, 1.0);
  return c * w * w;
}
void main() {
  o = vec4((tap(uv + uTexel * vec2(-1, -1)) + tap(uv + uTexel * vec2(1, -1)) +
            tap(uv + uTexel * vec2(-1, 1)) + tap(uv + uTexel * vec2(1, 1))) * 0.25, 1.0);
}`;

/* A 9-tap gaussian along uDir, read with linear filtering in five fetches. */
const SW_LOOK_BLUR = `#version 300 es
precision highp float;
in vec2 uv; out vec4 o;
uniform sampler2D uTex; uniform vec2 uDir;
void main() {
  vec3 s = texture(uTex, uv).rgb * 0.227027;
  s += (texture(uTex, uv + uDir * 1.3846).rgb + texture(uTex, uv - uDir * 1.3846).rgb) * 0.316216;
  s += (texture(uTex, uv + uDir * 3.2308).rgb + texture(uTex, uv - uDir * 3.2308).rgb) * 0.070270;
  o = vec4(s, 1.0);
}`;

/* The finish, in the order a film print gets it: lens, glow, grade, print
   curve, then what lies on the print (texture, vignette, grain) and the matte. */
const SW_LOOK_FINAL = `#version 300 es
precision highp float;
in vec2 uv; out vec4 o;
uniform sampler2D uSrc, uBloom;
uniform vec2 uRes, uShift, uBloomMix, uTexture;
uniform float uZoom, uScale, uFrame, uMatte;
uniform vec4 uTone, uGrade, uGrain;
uniform vec3 uLens;
const vec3 LUMA = vec3(0.2126, 0.7152, 0.0722);
float h12(vec2 p) { vec3 p3 = fract(vec3(p.xyx) * 0.1031); p3 += dot(p3, p3.yzx + 33.33); return fract((p3.x + p3.y) * p3.z); }
float vn(vec2 p) {
  vec2 i = floor(p), f = fract(p), u = f * f * (3.0 - 2.0 * f);
  return mix(mix(h12(i), h12(i + vec2(1, 0)), u.x), mix(h12(i + vec2(0, 1)), h12(i + vec2(1, 1)), u.x), u.y);
}
float grain(vec2 px, float ch) {
  vec2 off = vec2(h12(vec2(uFrame + ch * 101.0, 7.0)), h12(vec2(7.0 + ch * 17.0, uFrame + 7.0))) * 512.0;
  vec2 q = px / (uGrain.y * uScale);
  return (vn(q + off) + vn(q * 1.7 + off.yx + 31.0)) * 0.5 - 0.5;
}
float curve(float x) {
  float knee = uTone.y;
  x = clamp(x, 0.0, 1.0);
  float y = x <= knee ? x : knee + (1.0 - knee) * (1.0 - exp(-(x - knee) / max(1.0 - knee, 1e-4)));
  return uTone.x + (1.0 - uTone.x) * mix(y, y * y * (3.0 - 2.0 * y), uTone.z);
}
void main() {
  vec2 d = (uv - 0.5) / uZoom;
  d *= (1.0 + uLens.y * dot(d, d)) / (1.0 + uLens.y * 0.5);
  vec2 st = 0.5 + d - uShift / uRes;
  vec2 fringe = d / 0.7071 * uLens.x * uScale / uRes;
  vec4 src = texture(uSrc, st);
  vec3 c = vec3(texture(uSrc, st + fringe).r, src.g, texture(uSrc, st - fringe).b);
  vec3 glow = texture(uBloom, st).rgb;
  c += glow * uBloomMix.x + glow * uBloomMix.y * vec3(1.0, 0.42, 0.18);
  c *= exp2(uGrade.x);
  c = (c - 0.5) * (1.0 + uGrade.y) + 0.5;
  c = mix(vec3(dot(c, LUMA)), c, 1.0 + uGrade.z);
  c *= vec3(1.0 + 0.25 * uGrade.w, 1.0 + 0.04 * uGrade.w, 1.0 - 0.25 * uGrade.w);   // after saturation: a sepia stays sepia
  c = vec3(curve(c.r), curve(c.g), curve(c.b));
  c = clamp(c + uTone.w * (c - 0.5) * vec3(1.0, 0.0, -1.0), 0.0, 1.0);
  vec2 px = uv * uRes;
  if (uTexture.x > 0.5) {
    float m;
    if (uTexture.x < 1.5) m = 0.8 + 0.2 * (0.6 * vn(px / (2.5 * uScale)) + 0.4 * vn(px / (9.0 * uScale) + 17.0));
    else if (uTexture.x < 2.5) m = fract(px.y / (3.0 * uScale)) < 0.34 ? 0.7 : 1.0;
    else {
      vec2 cell = fract(mat2(0.7071, -0.7071, 0.7071, 0.7071) * px / (7.0 * uScale)) - 0.5;
      float r = 0.55 * sqrt(1.0 - clamp(dot(c, LUMA), 0.0, 1.0));
      m = 1.0 - 0.85 * (1.0 - smoothstep(r - 0.08, r + 0.08, length(cell)));
    }
    c *= mix(1.0, m, uTexture.y);
  }
  c *= 1.0 - uLens.z * smoothstep(0.45, 1.0, length((uv - 0.5) * uRes) / (0.5 * length(uRes)));
  if (uGrain.x > 0.0) {
    float w = 0.35 + 0.65 * (1.0 - abs(dot(c, LUMA) * 2.0 - 1.0));
    float n = grain(px, 0.0);
    c += mix(vec3(n), vec3(n, grain(px, 1.0), grain(px, 2.0)), uGrain.w) * uGrain.x * w;
  }
  bool bar = uMatte > 0.0 && abs(uv.y - 0.5) > 0.5 * uRes.x / uMatte / uRes.y;
  o = bar ? vec4(0.0, 0.0, 0.0, 1.0) : vec4(clamp(c, 0.0, 1.0), src.a);
}`;

/* The GPU side: three programs, the source texture and two quarter-size
   glow buffers, sized to the canvas they finish. */
function swLookBuild(canvas, gl) {
  const shader = (type, text) => {
    const s = gl.createShader(type);
    gl.shaderSource(s, text);
    gl.compileShader(s);
    if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
    return s;
  };
  const vs = shader(gl.VERTEX_SHADER, SW_LOOK_VS);
  const program = text => {
    const p = gl.createProgram();
    gl.attachShader(p, vs);
    gl.attachShader(p, shader(gl.FRAGMENT_SHADER, text));
    gl.bindAttribLocation(p, 0, 'p');
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
    const at = new Map();
    p.u = name => { if (!at.has(name)) at.set(name, gl.getUniformLocation(p, name)); return at.get(name); };
    return p;
  };
  const bright = program(SW_LOOK_BRIGHT), blur = program(SW_LOOK_BLUR), final = program(SW_LOOK_FINAL);

  gl.bindVertexArray(gl.createVertexArray());
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const texture = () => {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
    return t;
  };
  const src = texture();
  const glow = [0, 1].map(() => { const tex = texture(), fb = gl.createFramebuffer(); return { tex, fb }; });
  let w = 0, h = 0, qw = 0, qh = 0;

  const pass = (p, target, vw, vh) => {
    gl.bindFramebuffer(gl.FRAMEBUFFER, target);
    gl.viewport(0, 0, vw, vh);
    gl.useProgram(p);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  };
  const bind = (unit, tex) => { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, tex); };

  return {
    canvas,
    size(nw, nh) {
      if (nw === w && nh === h) return;
      w = canvas.width = nw; h = canvas.height = nh;
      qw = Math.max(1, Math.round(w / 4)); qh = Math.max(1, Math.round(h / 4));
      for (const g of glow) {
        gl.bindTexture(gl.TEXTURE_2D, g.tex);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, qw, qh, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
        gl.bindFramebuffer(gl.FRAMEBUFFER, g.fb);
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, g.tex, 0);
        gl.clearColor(0, 0, 0, 1);
        gl.clear(gl.COLOR_BUFFER_BIT);
      }
    },
    /* source: the drawn picture; frame: the film's frame index (grain, weave) */
    run(source, L, frame) {
      const scale = Math.min(w, h) / 1080;
      bind(0, src);
      gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, source);

      const b = L.bloom;
      if (b.intensity > 0 || b.halation > 0) {
        gl.useProgram(bright);
        gl.uniform1i(bright.u('uSrc'), 0);
        gl.uniform2f(bright.u('uTexel'), 1 / w, 1 / h);
        gl.uniform1f(bright.u('uThreshold'), b.threshold);
        pass(bright, glow[0].fb, qw, qh);
        gl.useProgram(blur);
        gl.uniform1i(blur.u('uTex'), 0);
        /* two rounds, the second twice as wide: a soft glow without a ring */
        const step = 1 + b.radius * 2.5;
        for (const k of [step, step * 2]) {
          bind(0, glow[0].tex); gl.uniform2f(blur.u('uDir'), k / qw, 0); pass(blur, glow[1].fb, qw, qh);
          bind(0, glow[1].tex); gl.uniform2f(blur.u('uDir'), 0, k / qh); pass(blur, glow[0].fb, qw, qh);
        }
        bind(0, src);
      }

      /* gate weave: a seeded sub-pixel drift, new every frame, with a little
         overscan so the frame's edge never shows */
      const px = L.weave * scale;
      const shift = [
        px * (0.6 * (2 * swLookNoise(frame * 0.37 + 11) - 1) + 0.4 * (2 * hash01(frame + 0.17) - 1)),
        0.7 * px * (0.6 * (2 * swLookNoise(frame * 0.31 + 47) - 1) + 0.4 * (2 * hash01(frame + 0.61) - 1))
      ];
      const t = L.tone, g = L.grade, l = L.lens, gr = L.grain;
      gl.useProgram(final);
      gl.uniform1i(final.u('uSrc'), 0);
      bind(1, glow[0].tex);
      gl.uniform1i(final.u('uBloom'), 1);
      gl.uniform2f(final.u('uRes'), w, h);
      gl.uniform2f(final.u('uShift'), shift[0], shift[1]);
      gl.uniform1f(final.u('uZoom'), 1 + 3 * px / Math.min(w, h));
      gl.uniform1f(final.u('uScale'), scale);
      gl.uniform1f(final.u('uFrame'), Math.floor(frame / Math.max(1, gr.hold)));
      gl.uniform1f(final.u('uMatte'), L.matte);
      gl.uniform4f(final.u('uTone'), t.lift, t.knee, t.contrast, t.split);
      gl.uniform4f(final.u('uGrade'), g.exposure, g.contrast, g.saturation, g.warmth);
      gl.uniform4f(final.u('uGrain'), gr.amount, gr.size, gr.hold, gr.chroma);
      gl.uniform3f(final.u('uLens'), l.chromatic, l.distortion, l.vignette);
      gl.uniform2f(final.u('uBloomMix'), b.intensity, b.halation);
      gl.uniform2f(final.u('uTexture'), SW_TEXTURE_KINDS[L.texture.kind] || 0, L.texture.amount);
      pass(final, null, w, h);
      bind(0, null);
    }
  };
}

/* Made on the first frame that needs it; false once WebGL2 is missing, so
   the film is still drawn, unfinished, and says so once. */
let swLookGPU = null;
function swLookContext(w, h) {
  if (swLookGPU === false) return null;
  if (!swLookGPU) {
    const c = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(w, h)
      : Object.assign(document.createElement('canvas'), { width: w, height: h });
    const gl = c.getContext('webgl2', { premultipliedAlpha: false, antialias: false, preserveDrawingBuffer: true });
    try {
      if (!gl) throw new Error('no WebGL2 here');
      swLookGPU = swLookBuild(c, gl);
    } catch (e) {
      swLookGPU = false;
      console.error('the film look is off:', e && e.message || e);
      return null;
    }
  }
  swLookGPU.size(w, h);
  return swLookGPU;
}

/* The shutter: a frame is the average of `samples` draws spread over the
   time the shutter is open, centred on the frame and kept inside the shot,
   so a cut never blends two shots. Where the first and last draw match
   (compared at 64 px wide) nothing moves and one sharp draw is kept, so the
   extra draws cost time only where something moves. */
const SW_SHUTTER_STILL = 0.6;
let swShutterBuf = null, swShutterProbe = null;
function swShutterProbeOf(canvas) {
  const p = swShutterProbe;
  p.ctx.drawImage(canvas, 0, 0, p.w, p.h);
  return p.ctx.getImageData(0, 0, p.w, p.h).data;
}
function swShutter(canvas, shutter, time, draw, opts) {
  const n = shutter.samples, open = shutter.angle / 360 / (opts.fps || 30);
  const from = opts.span ? opts.span[0] : -Infinity, to = opts.span ? opts.span[1] - 1e-4 : Infinity;
  const at = s => Math.min(to, Math.max(from, time + ((s + 0.5) / n - 0.5) * open));
  if (!swShutterBuf) {
    swShutterBuf = document.createElement('canvas');
    const pc = document.createElement('canvas');
    swShutterProbe = { canvas: pc, ctx: pc.getContext('2d', { willReadFrequently: true }), w: 64, h: 0 };
  }
  if (swShutterBuf.width !== canvas.width || swShutterBuf.height !== canvas.height) {
    swShutterBuf.width = canvas.width; swShutterBuf.height = canvas.height;
  }
  const p = swShutterProbe, ph = Math.max(1, Math.round(64 * canvas.height / canvas.width));
  if (p.h !== ph) { p.h = p.canvas.height = ph; p.canvas.width = p.w; }
  const acc = swShutterBuf.getContext('2d');
  acc.globalCompositeOperation = 'copy'; acc.globalAlpha = 1;
  draw(at(0));
  acc.drawImage(canvas, 0, 0);
  const first = swShutterProbeOf(canvas);
  draw(at(n - 1));
  const last = swShutterProbeOf(canvas);
  let diff = 0;
  for (let k = 0; k < first.length; k += 4) {
    diff += Math.abs(first[k] - last[k]) + Math.abs(first[k + 1] - last[k + 1]) + Math.abs(first[k + 2] - last[k + 2]);
  }
  if (diff / (0.75 * first.length) < SW_SHUTTER_STILL) { draw(time); return canvas; }
  acc.globalCompositeOperation = 'source-over';
  acc.globalAlpha = 1 / 2;
  acc.drawImage(canvas, 0, 0);
  for (let s = 1; s < n - 1; s++) {
    draw(at(s));
    acc.globalAlpha = 1 / (s + 2);
    acc.drawImage(canvas, 0, 0);
  }
  acc.globalAlpha = 1;
  return swShutterBuf;
}

function swLookCopy(ctx, from) {
  ctx.save();
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = 1;
  ctx.filter = 'none';
  ctx.globalCompositeOperation = 'copy';
  ctx.drawImage(from, 0, 0);
  ctx.restore();
}

/* One frame of the picture through the look. draw(time) paints the canvas at
   a film time. opts: fps (grain and weave change once a frame; the shutter's
   open time), span [from, to) of the shot holding `time`, and still: false
   while the film plays live, when the shutter's extra draws wait for a
   paused frame or the render. */
function swFilm(canvas, ctx, look, time, draw, opts) {
  const L = swLookResolve(look);
  const picture = swPictureTime(L, time);
  if (!L) { draw(picture); return; }
  let source = canvas;
  if (L.shutter && opts.still) source = swShutter(canvas, L.shutter, picture, draw, opts);
  else draw(picture);
  const gpu = swLookFinishes(L) ? swLookContext(canvas.width, canvas.height) : null;
  if (gpu) {
    gpu.run(source, L, Math.floor(time * (opts.fps || 30) + 1e-6));
    swLookCopy(ctx, gpu.canvas);
  } else if (source !== canvas) swLookCopy(ctx, source);
}
