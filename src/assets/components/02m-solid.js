/* Solid things: real three-dimensional shapes, lit, shadowed and seen
   through a camera that can go round them. Where sw.space arranges flat
   drawings by distance, this draws surfaces: a box has six faces whatever
   side it is seen from, a sphere shades from its lit side to its dark one,
   and each thing's shadow falls on the ground and on the things behind it.

     sw.solid(ctx, {
       camera: { yaw: 35, pitch: 22, distance: 9, target: [0, 1, 0], fov: 38 },
       light: { yaw: -40, pitch: 55, ambient: 0.46 },
       ground: { color: '#E9DFC8' },            'shadow': only the shadows, over what is already drawn
       things: [
         { shape: 'box', size: [2, 2, 2], at: [0, 1, 0], turn: [0, time * 40, 0], color: '#D9534F' },
         { shape: 'sphere', size: 0.8, at: [2.2, 0.8, 0.4], color: '#2F80ED', shine: 0.6 },
         { shape: 'cylinder', size: [0.5, 2.4], at: [-2, 1.2, 0], color: '#27AE60' },
         { obj: params.model, at: [0, 0, 2], scale: 0.5, color: '#8E7CC3' }
       ]
     });

   Shapes: box [w, h, d], sphere r, cylinder [r, h], cone [r, h], torus
   [R, r], plane [w, d]; obj is a model as Wavefront OBJ text (v and f
   lines). Lengths are the scene's own units, angles degrees, y is up. It
   is drawn with WebGL into a picture of its own and laid into the frame
   (box {x, y, w, h}, the whole frame by default); where there is no WebGL
   nothing is drawn and the call says so. */

/* 4 x 4 matrices, column by column, as WebGL takes them. */
const swM4 = {
  mul(a, b) {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
    return o;
  },
  perspective(fovDeg, aspect, near, far) {
    const f = 1 / Math.tan(fovDeg * Math.PI / 360), o = new Float32Array(16);
    o[0] = f / aspect; o[5] = f; o[10] = (far + near) / (near - far); o[11] = -1; o[14] = 2 * far * near / (near - far);
    return o;
  },
  ortho(half, near, far) {
    const o = new Float32Array(16);
    o[0] = 1 / half; o[5] = 1 / half; o[10] = 2 / (near - far); o[14] = (far + near) / (near - far); o[15] = 1;
    return o;
  },
  lookAt(eye, at, up) {
    const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    const unit = v => { const l = Math.hypot(v[0], v[1], v[2]) || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
    const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    const z = unit(sub(eye, at)), x = unit(cross(up, z)), y = cross(z, x);
    return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, eye), -dot(y, eye), -dot(z, eye), 1]);
  },
  /* where a thing is: moved to `at`, turned (degrees about x, then y, then z) and scaled */
  place(at, turn, scale) {
    const [rx, ry, rz] = (turn || [0, 0, 0]).map(d => ecN(d, 0) * Math.PI / 180);
    const cx = Math.cos(rx), sx = Math.sin(rx), cy = Math.cos(ry), sy = Math.sin(ry), cz = Math.cos(rz), sz = Math.sin(rz);
    const s = Array.isArray(scale) ? scale : [ecN(scale, 1), ecN(scale, 1), ecN(scale, 1)];
    /* R = Rz * Ry * Rx */
    const r = [cz * cy, sz * cy, -sy, cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx, cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx];
    return new Float32Array([r[0] * s[0], r[1] * s[0], r[2] * s[0], 0, r[3] * s[1], r[4] * s[1], r[5] * s[1], 0, r[6] * s[2], r[7] * s[2], r[8] * s[2], 0, ecN(at && at[0], 0), ecN(at && at[1], 0), ecN(at && at[2], 0), 1]);
  },
  point(m, p) {
    const w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    return [(m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]) / w, (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]) / w, (m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]) / w];
  }
};

/* A shape as triangles: {positions, normals} flat lists, three numbers a
   corner, every face with its own corners so its edges stay sharp. */
function swSolidShape(shape, size) {
  const P = [], N = [];
  const tri = (a, b, c, na, nb, nc) => {
    let n = na;
    if (!n) {
      const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
      n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
      const l = Math.hypot(n[0], n[1], n[2]) || 1;
      n = [n[0] / l, n[1] / l, n[2] / l];
    }
    P.push(...a, ...b, ...c);
    N.push(...n, ...(nb || n), ...(nc || n));
  };
  const quad = (a, b, c, d, n) => { tri(a, b, c, n, n, n); tri(a, c, d, n, n, n); };
  const list = Array.isArray(size) ? size : [size];
  const num = (i, d) => Math.max(1e-4, ecN(list[i], d));
  const ring = 40;
  if (shape === 'box') {
    const w = num(0, 1) / 2, h = num(1, num(0, 1)) / 2, d = num(2, num(0, 1)) / 2;
    quad([-w, -h, d], [w, -h, d], [w, h, d], [-w, h, d], [0, 0, 1]);
    quad([w, -h, -d], [-w, -h, -d], [-w, h, -d], [w, h, -d], [0, 0, -1]);
    quad([w, -h, d], [w, -h, -d], [w, h, -d], [w, h, d], [1, 0, 0]);
    quad([-w, -h, -d], [-w, -h, d], [-w, h, d], [-w, h, -d], [-1, 0, 0]);
    quad([-w, h, d], [w, h, d], [w, h, -d], [-w, h, -d], [0, 1, 0]);
    quad([-w, -h, -d], [w, -h, -d], [w, -h, d], [-w, -h, d], [0, -1, 0]);
  } else if (shape === 'plane') {
    const w = num(0, 1) / 2, d = num(1, num(0, 1)) / 2;
    quad([-w, 0, d], [w, 0, d], [w, 0, -d], [-w, 0, -d], [0, 1, 0]);
  } else if (shape === 'sphere') {
    const r = num(0, 1), rows = 24;
    const at = (i, j) => { const th = Math.PI * i / rows, ph = 2 * Math.PI * j / ring; return [Math.sin(th) * Math.cos(ph), Math.cos(th), Math.sin(th) * Math.sin(ph)]; };
    for (let i = 0; i < rows; i++) for (let j = 0; j < ring; j++) {
      const a = at(i, j), b = at(i + 1, j), c = at(i + 1, j + 1), e = at(i, j + 1), s = v => [v[0] * r, v[1] * r, v[2] * r];
      tri(s(a), s(c), s(b), a, c, b); tri(s(a), s(e), s(c), a, e, c);
    }
  } else if (shape === 'cylinder' || shape === 'cone') {
    const r = num(0, 0.5), h = num(1, 1) / 2, top = shape === 'cone' ? 0 : r, slope = shape === 'cone' ? r / (2 * h) : 0;
    for (let j = 0; j < ring; j++) {
      const a0 = 2 * Math.PI * j / ring, a1 = 2 * Math.PI * (j + 1) / ring, c0 = Math.cos(a0), s0 = Math.sin(a0), c1 = Math.cos(a1), s1 = Math.sin(a1);
      const lean = Math.hypot(1, slope), n0 = [c0 / lean, slope / lean, s0 / lean], n1 = [c1 / lean, slope / lean, s1 / lean];
      tri([r * c0, -h, r * s0], [top * c1, h, top * s1], [r * c1, -h, r * s1], n0, n1, n1);
      if (top) tri([r * c0, -h, r * s0], [top * c0, h, top * s0], [top * c1, h, top * s1], n0, n0, n1);
      tri([0, -h, 0], [r * c0, -h, r * s0], [r * c1, -h, r * s1], [0, -1, 0], [0, -1, 0], [0, -1, 0]);
      if (top) tri([0, h, 0], [top * c1, h, top * s1], [top * c0, h, top * s0], [0, 1, 0], [0, 1, 0], [0, 1, 0]);
    }
  } else if (shape === 'torus') {
    const R = num(0, 1), r = num(1, 0.3), tube = 20;
    const at = (i, j) => {
      const u = 2 * Math.PI * i / ring, v = 2 * Math.PI * j / tube, n = [Math.cos(v) * Math.cos(u), Math.sin(v), Math.cos(v) * Math.sin(u)];
      return { p: [(R + r * Math.cos(v)) * Math.cos(u), r * Math.sin(v), (R + r * Math.cos(v)) * Math.sin(u)], n };
    };
    for (let i = 0; i < ring; i++) for (let j = 0; j < tube; j++) {
      const a = at(i, j), b = at(i + 1, j), c = at(i + 1, j + 1), e = at(i, j + 1);
      tri(a.p, c.p, b.p, a.n, c.n, b.n); tri(a.p, e.p, c.p, a.n, e.n, c.n);
    }
  }
  return { positions: new Float32Array(P), normals: new Float32Array(N) };
}

/* A model from Wavefront OBJ text: its `v` corners and `f` faces (faces of
   more than three corners are fanned into triangles), each face flat. */
function swSolidObj(text) {
  const corners = [], P = [], N = [];
  for (const line of String(text || '').split('\n')) {
    const part = line.trim().split(/\s+/);
    if (part[0] === 'v') corners.push([Number(part[1]) || 0, Number(part[2]) || 0, Number(part[3]) || 0]);
    else if (part[0] === 'f') {
      const ids = part.slice(1).map(p => { const n = parseInt(p, 10); return n < 0 ? corners.length + n : n - 1; }).filter(n => corners[n]);
      for (let i = 1; i + 1 < ids.length; i++) {
        const a = corners[ids[0]], b = corners[ids[i]], c = corners[ids[i + 1]];
        const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], l = Math.hypot(n[0], n[1], n[2]) || 1;
        P.push(...a, ...b, ...c);
        for (let k = 0; k < 3; k++) N.push(n[0] / l, n[1] / l, n[2] / l);
      }
    }
  }
  return { positions: new Float32Array(P), normals: new Float32Array(N) };
}

/* A model's text as a short name for its shapes: FNV-1a over all of it,
   so two models that differ anywhere are kept apart (models made in code
   share their first corners and their faces, and often their length). */
function swSolidKey(text) {
  let h = 0x811c9dc5;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 0x01000193);
  return 'obj:' + text.length + ':' + (h >>> 0).toString(36);
}

/* The one WebGL picture solids are drawn into, with its programs and the
   shapes it has already been given. */
let swSolidGL = null;
function swSolidContext(W, H) {
  if (typeof OffscreenCanvas !== 'function') return null;
  if (swSolidGL && (swSolidGL.canvas.width !== W || swSolidGL.canvas.height !== H)) swSolidGL = null;
  if (swSolidGL) return swSolidGL.gl.isContextLost() ? (swSolidGL = null) : swSolidGL;
  const canvas = new OffscreenCanvas(W, H);
  const gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: true, depth: true });
  if (!gl) return null;
  const program = (vs, fs) => {
    const p = gl.createProgram();
    for (const [type, src] of [[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, '#version 300 es\nprecision highp float;\nprecision highp sampler2DShadow;\n' + src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error('solid shader: ' + gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.bindAttribLocation(p, 0, 'aPos'); gl.bindAttribLocation(p, 1, 'aNor');
    gl.linkProgram(p);
    if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error('solid program: ' + gl.getProgramInfoLog(p));
    return p;
  };
  /* the light's view of the scene: only how far each surface is from it */
  const depth = program('in vec3 aPos; uniform mat4 uModel, uLight; void main() { gl_Position = uLight * uModel * vec4(aPos, 1.0); }', 'void main() {}');
  const lit = program(
    'in vec3 aPos; in vec3 aNor; uniform mat4 uModel, uView, uLight; uniform mat3 uNormal; out vec3 vNor; out vec3 vWorld; out vec4 vLight;'
    + 'void main() { vec4 w = uModel * vec4(aPos, 1.0); vWorld = w.xyz; vNor = uNormal * aNor; vLight = uLight * w; gl_Position = uView * w; }',
    'in vec3 vNor; in vec3 vWorld; in vec4 vLight; uniform vec3 uColor, uToLight, uEye, uLightColor, uMiddle; uniform float uAmbient, uShine, uOnlyShadow, uFade; uniform sampler2DShadow uShadow; out vec4 o;'
    + 'void main() { vec3 n = normalize(vNor); if (!gl_FrontFacing) n = -n; float facing = max(dot(n, uToLight), 0.0);'
    + ' vec3 l = vLight.xyz / vLight.w * 0.5 + 0.5; float lit = 0.0; float bias = 0.0025 + 0.004 * (1.0 - facing);'
    + ' for (int x = -1; x <= 1; x++) for (int y = -1; y <= 1; y++) lit += texture(uShadow, vec3(l.xy + vec2(x, y) / 2048.0, l.z - bias));'
    + ' lit = (l.x < 0.0 || l.x > 1.0 || l.y < 0.0 || l.y > 1.0 || l.z > 1.0) ? 1.0 : lit / 9.0;'
    /* the ground thins out toward its edge, so it has none */
    + ' float there = uFade > 0.0 ? 1.0 - smoothstep(uFade * 0.55, uFade, distance(vWorld.xz, uMiddle.xz)) : 1.0;'
    + ' if (uOnlyShadow > 0.5) { float a = (1.0 - lit) * 0.34 * there; o = vec4(vec3(0.03, 0.05, 0.1) * a, a); return; }'
    /* the sky lights what faces up a little more than what faces down, and
       a little light comes from where the eye is, so no side goes black */
    + ' vec3 toEye = normalize(uEye - vWorld); float sky = uAmbient * (0.86 + 0.14 * n.y) + 0.14 * max(dot(n, toEye), 0.0);'
    + ' vec3 h = normalize(uToLight + toEye); float spec = pow(max(dot(n, h), 0.0), 48.0) * uShine * lit * facing;'
    + ' vec3 c = uColor * (sky + (1.0 - uAmbient) * facing * (0.25 + 0.75 * lit) * uLightColor) + vec3(spec); o = vec4(c * there, there); }'
  );
  const shadow = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, shadow);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.DEPTH_COMPONENT24, 2048, 2048, 0, gl.DEPTH_COMPONENT, gl.UNSIGNED_INT, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL);
  const frame = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, frame);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, shadow, 0);
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  swSolidGL = { canvas, gl, depth, lit, shadow, frame, shapes: new Map() };
  return swSolidGL;
}

/* '#RRGGBB' as three numbers 0..1. */
function swSolidColor(hex, fallback) {
  const m = /^#?([0-9a-f]{6})/i.exec(String(hex || '')) || /^#?([0-9a-f]{6})/i.exec(fallback);
  const n = parseInt(m[1], 16);
  return [(n >> 16 & 255) / 255, (n >> 8 & 255) / 255, (n & 255) / 255];
}

/* Solid things in three dimensions, lit and shadowed, seen through a
   camera: spec {camera {yaw, pitch, distance, target [x, y, z], fov},
   light {yaw, pitch, ambient, color}, ground {color | 'shadow', y, size}
   | false, things [{shape: box | sphere | cylinder | cone | torus | plane,
   size, at [x, y, z], turn [x, y, z] degrees, scale, color, shine} | {obj:
   'OBJ text', at, turn, scale, color}], box {x, y, w, h} (where in the
   frame; all of it by default)}. Units are the scene's own, y is up.
   Returns {ok, project([x, y, z]) -> {x, y} in the frame's pixels, so a
   label or a figure can be put where a thing is}. */
SWDraw.solid = (ctx, spec, o) => {
  spec = spec && typeof spec === 'object' ? spec : {};
  o = o || {};
  const W = Math.round(ecN(o.W, 1080)), H = Math.round(ecN(o.H, 1920));
  const box = spec.box && typeof spec.box === 'object' ? spec.box : {};
  const bx = ecN(box.x, 0), by = ecN(box.y, 0), bw = Math.max(2, ecN(box.w, W)), bh = Math.max(2, ecN(box.h, H));
  const cam = spec.camera || {}, lightSpec = spec.light || {};
  const rad = d => ecN(d, 0) * Math.PI / 180;
  const target = Array.isArray(cam.target) ? cam.target.map(v => ecN(v, 0)) : [0, 0, 0];
  const dist = Math.max(0.01, ecN(cam.distance, 8)), yaw = rad(ecN(cam.yaw, 30)), pitch = rad(ecClamp(ecN(cam.pitch, 20), -89, 89));
  const eye = [target[0] + dist * Math.cos(pitch) * Math.sin(yaw), target[1] + dist * Math.sin(pitch), target[2] + dist * Math.cos(pitch) * Math.cos(yaw)];
  const view = swM4.mul(swM4.perspective(ecClamp(ecN(cam.fov, 40), 5, 120), bw / bh, Math.max(0.01, dist / 100), dist * 20 + 100), swM4.lookAt(eye, target, [0, 1, 0]));
  /* where a point of the scene is in the frame */
  const project = p => { const q = swM4.point(view, p); return { x: bx + (q[0] * 0.5 + 0.5) * bw, y: by + (0.5 - q[1] * 0.5) * bh }; };
  const G = swSolidContext(Math.round(bw), Math.round(bh));
  if (!G) return { ok: false, project };
  const gl = G.gl;
  const things = (Array.isArray(spec.things) ? spec.things : []).filter(t => t && typeof t === 'object');
  const ground = spec.ground === false ? null : (spec.ground && typeof spec.ground === 'object' ? spec.ground : {});
  /* everything to draw: its triangles, where it is, its surface */
  const items = [];
  const buffers = (key, make) => {
    let b = G.shapes.get(key);
    if (!b) {
      const mesh = make();
      b = { count: mesh.positions.length / 3, vao: gl.createVertexArray() };
      gl.bindVertexArray(b.vao);
      for (const [slot, data] of [[0, mesh.positions], [1, mesh.normals]]) {
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
        gl.enableVertexAttribArray(slot);
        gl.vertexAttribPointer(slot, 3, gl.FLOAT, false, 0, 0);
      }
      gl.bindVertexArray(null);
      /* a film's models are few: the oldest goes when there are many */
      if (G.shapes.size > 64) G.shapes.delete(G.shapes.keys().next().value);
      G.shapes.set(key, b);
    }
    return b;
  };
  let reach = 1;
  for (const t of things) {
    const mesh = typeof t.obj === 'string' ? buffers(swSolidKey(t.obj), () => swSolidObj(t.obj))
      : buffers(String(t.shape || 'box') + ':' + JSON.stringify(t.size == null ? 1 : t.size), () => swSolidShape(String(t.shape || 'box'), t.size == null ? 1 : t.size));
    if (!mesh.count) continue;
    const at = Array.isArray(t.at) ? t.at : [0, 0, 0];
    items.push({ mesh, model: swM4.place(at, t.turn, t.scale), color: swSolidColor(t.color, '#8A8F96'), shine: ecClamp(ecN(t.shine, 0.15), 0, 1), only: 0 });
    const far = Array.isArray(t.size) ? Math.hypot(...t.size.map(v => ecN(v, 1))) : ecN(t.size, 1) * 2;
    reach = Math.max(reach, Math.hypot(ecN(at[0], 0) - target[0], ecN(at[1], 0) - target[1], ecN(at[2], 0) - target[2]) + far * ecN(Array.isArray(t.scale) ? Math.max(...t.scale) : t.scale, 1));
  }
  if (ground) {
    const size = ecN(ground.size, reach * 10);
    items.push({ fade: size / 2, mesh: buffers('plane:' + size, () => swSolidShape('plane', [size, size])), model: swM4.place([target[0], ecN(ground.y, 0), target[2]]), color: swSolidColor(ground.color, '#E6E1D6'), shine: 0, only: ground.color === 'shadow' ? 1 : 0, ground: true });
  }
  const ly = rad(ecN(lightSpec.yaw, -40)), lp = rad(ecClamp(ecN(lightSpec.pitch, 55), 5, 89));
  const toLight = [Math.cos(lp) * Math.sin(ly), Math.sin(lp), Math.cos(lp) * Math.cos(ly)];
  const from = [target[0] + toLight[0] * reach * 3, target[1] + toLight[1] * reach * 3, target[2] + toLight[2] * reach * 3];
  const lightM = swM4.mul(swM4.ortho(reach * 1.6, 0.01, reach * 8), swM4.lookAt(from, target, Math.abs(toLight[1]) > 0.98 ? [0, 0, 1] : [0, 1, 0]));
  const uni = (p, name) => gl.getUniformLocation(p, name);
  const draw = (p, withSurface) => {
    for (const it of items) {
      if (!withSurface && it.ground) continue;
      gl.uniformMatrix4fv(uni(p, 'uModel'), false, it.model);
      if (withSurface) {
        /* the surface's directions turn with the thing, and stay square to it under an uneven scale */
        const m = it.model, a = [m[0], m[1], m[2]], b = [m[4], m[5], m[6]], c = [m[8], m[9], m[10]];
        const inv = v => { const l = v[0] * v[0] + v[1] * v[1] + v[2] * v[2] || 1; return [v[0] / l, v[1] / l, v[2] / l]; };
        const ia = inv(a), ib = inv(b), ic = inv(c);
        gl.uniformMatrix3fv(uni(p, 'uNormal'), false, new Float32Array([...ia, ...ib, ...ic]));
        gl.uniform3fv(uni(p, 'uColor'), it.color);
        gl.uniform1f(uni(p, 'uShine'), it.shine);
        gl.uniform1f(uni(p, 'uOnlyShadow'), it.only);
        gl.uniform1f(uni(p, 'uFade'), it.ground ? it.fade : 0);
      }
      gl.bindVertexArray(it.mesh.vao);
      gl.drawArrays(gl.TRIANGLES, 0, it.mesh.count);
    }
    gl.bindVertexArray(null);
  };
  gl.enable(gl.DEPTH_TEST);
  gl.disable(gl.BLEND);
  /* first what the light sees… */
  gl.bindFramebuffer(gl.FRAMEBUFFER, G.frame);
  gl.viewport(0, 0, 2048, 2048);
  gl.clear(gl.DEPTH_BUFFER_BIT);
  gl.useProgram(G.depth);
  gl.uniformMatrix4fv(uni(G.depth, 'uLight'), false, lightM);
  /* pushed a little away from the light, so no surface shadows itself */
  gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(2, 4);
  draw(G.depth, false);
  gl.disable(gl.POLYGON_OFFSET_FILL);
  /* …then what the camera sees, each surface asking the light whether it is reached */
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.viewport(0, 0, G.canvas.width, G.canvas.height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
  gl.useProgram(G.lit);
  gl.uniformMatrix4fv(uni(G.lit, 'uView'), false, view);
  gl.uniformMatrix4fv(uni(G.lit, 'uLight'), false, lightM);
  gl.uniform3fv(uni(G.lit, 'uToLight'), toLight);
  gl.uniform3fv(uni(G.lit, 'uEye'), eye);
  gl.uniform3fv(uni(G.lit, 'uLightColor'), swSolidColor(lightSpec.color, '#FFFFFF'));
  gl.uniform1f(uni(G.lit, 'uAmbient'), ecClamp(ecN(lightSpec.ambient, 0.46), 0, 1));
  gl.uniform3fv(uni(G.lit, 'uMiddle'), target);
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, G.shadow);
  gl.uniform1i(uni(G.lit, 'uShadow'), 0);
  draw(G.lit, true);
  ctx.drawImage(G.canvas, bx, by, bw, bh);
  return { ok: true, project };
};
