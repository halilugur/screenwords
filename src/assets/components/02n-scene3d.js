/* 3D scenes (scene3d_<slug>): a whole three.js scene described as data and
   drawn into the frame, every frame from the film's time.

     params.scene3d = {
       background: '#0E1116' | null,          null: transparent, over what is drawn under it
       fog: { color, near, far },
       environment: 'studio' | null,          a studio's light for reflections
       camera: { fov: 35, position: [0, 1.6, 7], target: [0, 1, 0],
                 orbit?: { radius, height, from (deg), speed (deg / s) } },
       lights: [{ type: 'ambient' | 'hemisphere' | 'directional' | 'point' | 'spot',
                  color, intensity, position, target, shadow: true }],
       ground: { color, size, shadowOnly },
       objects: [{ id, type, position, rotation (deg), scale, material: { color, metalness,
                   roughness, emissive, emissiveIntensity, opacity, wireframe, map },
                   spin: [x, y, z] (deg / s), float: { amount, speed }, shadow, children }],
       animate: [{ target: 'camera' | id, at: word id | seconds into the scene,
                   duration, ease, to: { position, rotation, scale, opacity, target, fov } }]
     }

   Types: box {size [w, h, d], radius}, sphere {radius}, cylinder {radius,
   height}, cone {radius, height}, torus {radius, tube}, capsule {radius,
   length}, plane {size [w, h]}, text {text, height, color, weight, font,
   background, padding, billboard} (set by the page's own fonts, so İ ı ğ ş
   are right), image {src, height | width} and phone {height, color, screen
   (an image), screenColor}. y is up, lengths are the scene's own units.

   Nothing moves by itself: every position is a function of the film's time
   (spin, float, orbit, animate), so a frame is the same however many times
   and in whatever order it is drawn. Steps of one target run in order, each
   from where the one before it left off. */

const SW3D = { renderer: null, canvas: null, env: null, warned: false };

function sw3dRenderer(W, H) {
  if (typeof THREE !== 'object' || typeof OffscreenCanvas !== 'function') return null;
  if (SW3D.renderer && SW3D.renderer.getContext().isContextLost()) { SW3D.renderer = null; SW3D.env = null; }
  if (!SW3D.renderer) {
    const canvas = new OffscreenCanvas(W, H);
    let r;
    try {
      r = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, preserveDrawingBuffer: true, powerPreference: 'high-performance' });
    } catch (err) {
      return null;
    }
    r.setPixelRatio(1);
    r.outputColorSpace = THREE.SRGBColorSpace;
    r.toneMapping = THREE.ACESFilmicToneMapping;
    r.shadowMap.enabled = true;
    r.shadowMap.type = THREE.PCFSoftShadowMap;
    SW3D.renderer = r;
    SW3D.canvas = canvas;
  }
  if (SW3D.canvas.width !== W || SW3D.canvas.height !== H) SW3D.renderer.setSize(W, H, false);
  return SW3D.renderer;
}

const sw3dNum = (v, d) => (typeof v === 'number' && isFinite(v) ? v : d);
const sw3dVec = (v, d) => (Array.isArray(v) && v.length >= 3 ? [sw3dNum(v[0], d[0]), sw3dNum(v[1], d[1]), sw3dNum(v[2], d[2])] : d.slice());
const sw3dScale = v => (typeof v === 'number' ? [v, v, v] : sw3dVec(v, [1, 1, 1]));
const sw3dRad = d => d * Math.PI / 180;

const SW3D_EASE = {
  linear: p => p,
  easeIn: p => p * p * p,
  easeOut: p => 1 - Math.pow(1 - p, 3),
  easeInOut: p => (p < 0.5 ? 4 * p * p * p : 1 - Math.pow(-2 * p + 2, 3) / 2),
  backOut: p => 1 + 2.70158 * Math.pow(p - 1, 3) + 1.70158 * Math.pow(p - 1, 2),
  spring: p => 1 - Math.exp(-6 * p) * Math.cos(9 * p)
};

/* A rounded rectangle of w x h, centred, as a flat shape to extrude. */
function sw3dRoundRect(w, h, r) {
  r = Math.max(0, Math.min(r, w / 2, h / 2));
  const s = new THREE.Shape(), x = -w / 2, y = -h / 2;
  s.moveTo(x + r, y);
  s.lineTo(x + w - r, y); s.quadraticCurveTo(x + w, y, x + w, y + r);
  s.lineTo(x + w, y + h - r); s.quadraticCurveTo(x + w, y + h, x + w - r, y + h);
  s.lineTo(x + r, y + h); s.quadraticCurveTo(x, y + h, x, y + h - r);
  s.lineTo(x, y + r); s.quadraticCurveTo(x, y, x + r, y);
  return s;
}

function sw3dSlab(w, h, d, r) {
  const bevel = Math.min(r * 0.5, d * 0.3);
  const g = new THREE.ExtrudeGeometry(sw3dRoundRect(w - bevel * 2, h - bevel * 2, Math.max(0, r - bevel)), {
    depth: Math.max(0.001, d - bevel * 2), bevelEnabled: bevel > 0, bevelThickness: bevel, bevelSize: bevel, bevelSegments: 4, curveSegments: 10
  });
  g.center();
  return g;
}

/* A picture as a texture once it has loaded; null (and the scene is built
   again) until then. */
function sw3dTexture(st, src) {
  if (!src) return null;
  const img = typeof getImage === 'function' ? getImage(src) : null;
  if (!img) { st.waiting = true; return null; }
  const t = new THREE.Texture(img);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  t.needsUpdate = true;
  st.disposables.push(t);
  return t;
}

/* Lines of type on a canvas, as a texture and its width / height. */
function sw3dTextTexture(st, o) {
  const px = 160, pad = sw3dNum(o.padding, o.background ? 0.35 : 0.08) * px;
  const weight = o.weight || 800, family = o.font || "'Montserrat', 'Mona Sans', sans-serif";
  const font = `${weight} ${px}px ${family}`;
  const lines = String(o.text == null ? '' : o.text).split('\n');
  const probe = new OffscreenCanvas(8, 8).getContext('2d');
  probe.font = font;
  const width = Math.ceil(Math.max(1, ...lines.map(l => probe.measureText(l).width)) + pad * 2);
  const lineH = px * 1.12, height = Math.ceil(lineH * lines.length + pad * 2);
  const c = new OffscreenCanvas(width, height), g = c.getContext('2d');
  if (o.background) {
    g.fillStyle = o.background;
    const r = Math.min(height / 2, sw3dNum(o.radius, 0.3) * px);
    g.beginPath(); g.roundRect(0, 0, width, height, r); g.fill();
  }
  g.font = font;
  g.fillStyle = o.color || '#FFFFFF';
  g.textBaseline = 'middle';
  g.textAlign = o.align === 'left' ? 'left' : o.align === 'right' ? 'right' : 'center';
  const x = g.textAlign === 'left' ? pad : g.textAlign === 'right' ? width - pad : width / 2;
  lines.forEach((l, i) => g.fillText(l, x, pad + lineH * (i + 0.5)));
  const t = new THREE.CanvasTexture(c);
  t.colorSpace = THREE.SRGBColorSpace;
  t.anisotropy = 8;
  st.disposables.push(t);
  return { texture: t, aspect: width / height, lines: lines.length };
}

function sw3dMaterial(st, m, fallback) {
  m = m || {};
  const opts = {
    color: new THREE.Color(m.color || fallback || '#D9D4CC'),
    metalness: sw3dNum(m.metalness, 0.1),
    roughness: sw3dNum(m.roughness, 0.55),
    wireframe: !!m.wireframe,
    flatShading: !!m.flat
  };
  if (m.emissive) { opts.emissive = new THREE.Color(m.emissive); opts.emissiveIntensity = sw3dNum(m.emissiveIntensity, 1); }
  const map = sw3dTexture(st, m.map);
  if (map) opts.map = map;
  const mat = m.unlit ? new THREE.MeshBasicMaterial({ color: opts.color, map: opts.map, wireframe: opts.wireframe }) : new THREE.MeshStandardMaterial(opts);
  const opacity = sw3dNum(m.opacity, 1);
  if (opacity < 1) { mat.transparent = true; mat.opacity = opacity; }
  st.disposables.push(mat);
  return mat;
}

function sw3dGeometry(st, g) {
  st.disposables.push(g);
  return g;
}

function sw3dObject(st, o) {
  let node;
  const type = o.type || 'box';
  const mesh = (geometry, material) => new THREE.Mesh(sw3dGeometry(st, geometry), material);
  if (type === 'group') {
    node = new THREE.Group();
  } else if (type === 'box') {
    const [w, h, d] = sw3dVec(o.size, [1, 1, 1]);
    const r = sw3dNum(o.radius, 0);
    node = mesh(r > 0 ? sw3dSlab(w, h, d, r) : new THREE.BoxGeometry(w, h, d), sw3dMaterial(st, o.material));
  } else if (type === 'sphere') {
    node = mesh(new THREE.SphereGeometry(sw3dNum(o.radius, 0.5), 64, 32), sw3dMaterial(st, o.material));
  } else if (type === 'cylinder') {
    node = mesh(new THREE.CylinderGeometry(sw3dNum(o.radiusTop, sw3dNum(o.radius, 0.5)), sw3dNum(o.radius, 0.5), sw3dNum(o.height, 1), 64), sw3dMaterial(st, o.material));
  } else if (type === 'cone') {
    node = mesh(new THREE.ConeGeometry(sw3dNum(o.radius, 0.5), sw3dNum(o.height, 1), 64), sw3dMaterial(st, o.material));
  } else if (type === 'torus') {
    node = mesh(new THREE.TorusGeometry(sw3dNum(o.radius, 0.6), sw3dNum(o.tube, 0.2), 32, 96), sw3dMaterial(st, o.material));
  } else if (type === 'capsule') {
    node = mesh(new THREE.CapsuleGeometry(sw3dNum(o.radius, 0.35), sw3dNum(o.length, 1), 12, 32), sw3dMaterial(st, o.material));
  } else if (type === 'plane') {
    const [w, h] = Array.isArray(o.size) ? o.size : [sw3dNum(o.size, 4), sw3dNum(o.size, 4)];
    node = mesh(new THREE.PlaneGeometry(w, h), sw3dMaterial(st, o.material));
  } else if (type === 'text') {
    const tx = sw3dTextTexture(st, o);
    const h = sw3dNum(o.height, 0.5) * tx.lines, w = h * tx.aspect;
    const mat = new THREE.MeshBasicMaterial({ map: tx.texture, transparent: true, side: THREE.DoubleSide, toneMapped: false });
    st.disposables.push(mat);
    node = mesh(new THREE.PlaneGeometry(w, h), mat);
    node.castShadow = false;
    node.userData.billboard = !!o.billboard;
    /* onTop: type that must stay readable whatever stands in front of it */
    if (o.onTop) { mat.depthTest = false; mat.depthWrite = false; node.renderOrder = 999; }
  } else if (type === 'image') {
    const tex = sw3dTexture(st, o.src);
    const img = tex && tex.image;
    const aspect = img ? img.naturalWidth / img.naturalHeight : 1;
    const h = o.width ? sw3dNum(o.width, 2) / aspect : sw3dNum(o.height, 2), w = o.width ? sw3dNum(o.width, 2) : h * aspect;
    const mat = new THREE.MeshBasicMaterial({ map: tex, color: tex ? 0xffffff : 0x333333, side: THREE.DoubleSide, toneMapped: false });
    st.disposables.push(mat);
    node = mesh(new THREE.PlaneGeometry(w, h), mat);
  } else if (type === 'phone') {
    /* A phone: a rounded slab and its screen, the picture filling the screen
       as `cover` would. */
    const h = sw3dNum(o.height, 3), w = h * 0.47, d = h * 0.05, r = h * 0.075;
    node = new THREE.Group();
    const body = mesh(sw3dSlab(w, h, d, r), sw3dMaterial(st, { color: o.color || '#1C1D21', metalness: 0.6, roughness: 0.32 }));
    body.castShadow = body.receiveShadow = true;
    node.add(body);
    const sw = w * 0.92, sh = h * 0.955;
    const tex = sw3dTexture(st, o.screen);
    if (tex && tex.image) {
      const ia = tex.image.naturalWidth / tex.image.naturalHeight, sa = sw / sh;
      if (ia > sa) { tex.repeat.set(sa / ia, 1); tex.offset.set((1 - sa / ia) / 2, 0); } else { tex.repeat.set(1, ia / sa); tex.offset.set(0, 1 - ia / sa); }
    }
    const screenShape = new THREE.ShapeGeometry(sw3dRoundRect(sw, sh, r * 0.8), 16);
    const uv = screenShape.attributes.uv, pos = screenShape.attributes.position;
    for (let i = 0; i < uv.count; i++) uv.setXY(i, pos.getX(i) / sw + 0.5, pos.getY(i) / sh + 0.5);
    const screenMat = new THREE.MeshBasicMaterial({ map: tex, color: tex ? 0xffffff : new THREE.Color(o.screenColor || '#0B0C10'), toneMapped: false });
    st.disposables.push(screenMat);
    const screen = mesh(screenShape, screenMat);
    screen.position.z = d / 2 + 0.002;
    node.add(screen);
  } else {
    throw new Error('3D object type "' + type + '" is unknown');
  }
  const pos = sw3dVec(o.position, [0, 0, 0]);
  const rot = sw3dVec(o.rotation, [0, 0, 0]);
  const scl = sw3dScale(o.scale);
  node.position.set(...pos);
  node.rotation.set(sw3dRad(rot[0]), sw3dRad(rot[1]), sw3dRad(rot[2]));
  node.scale.set(...scl);
  if (node.isMesh && type !== 'text' && type !== 'image') {
    node.castShadow = o.shadow !== false;
    node.receiveShadow = o.shadow !== false;
  }
  if (o.visible === false) node.visible = false;
  const base = { position: pos, rotation: rot, scale: scl, opacity: 1 };
  if (o.id) st.objects.set(String(o.id), { node, base, spin: sw3dVec(o.spin, [0, 0, 0]), float: o.float || null });
  (o.children || []).forEach(child => node.add(sw3dObject(st, child)));
  return node;
}

function sw3dBuild(spec, renderer, W, H) {
  const st = { scene: new THREE.Scene(), objects: new Map(), disposables: [], waiting: false };
  const s = st.scene;
  if (spec.background) s.background = new THREE.Color(spec.background);
  if (spec.fog) s.fog = new THREE.Fog(new THREE.Color(spec.fog.color || spec.background || '#000000'), sw3dNum(spec.fog.near, 8), sw3dNum(spec.fog.far, 30));
  if (spec.environment === 'studio' && THREE.RoomEnvironment) {
    if (!SW3D.env) {
      const pmrem = new THREE.PMREMGenerator(renderer);
      SW3D.env = pmrem.fromScene(new THREE.RoomEnvironment(), 0.04).texture;
      pmrem.dispose();
    }
    s.environment = SW3D.env;
  }
  const cam = spec.camera || {};
  st.camera = new THREE.PerspectiveCamera(sw3dNum(cam.fov, 35), W / H, 0.05, 500);
  st.cameraBase = { position: sw3dVec(cam.position, [0, 1.6, 7]), target: sw3dVec(cam.target, [0, 1, 0]), fov: sw3dNum(cam.fov, 35) };
  st.orbit = cam.orbit || null;
  const lights = Array.isArray(spec.lights) ? spec.lights : [{ type: 'hemisphere', intensity: 1.2 }, { type: 'directional', position: [4, 8, 5], intensity: 2.2, shadow: true }];
  for (const l of lights) {
    const color = new THREE.Color(l.color || '#FFFFFF'), intensity = sw3dNum(l.intensity, 1);
    let light;
    if (l.type === 'ambient') light = new THREE.AmbientLight(color, intensity);
    else if (l.type === 'hemisphere') light = new THREE.HemisphereLight(color, new THREE.Color(l.groundColor || '#3A3630'), intensity);
    else if (l.type === 'point') light = new THREE.PointLight(color, intensity * 10, sw3dNum(l.distance, 0));
    else if (l.type === 'spot') light = new THREE.SpotLight(color, intensity * 10, sw3dNum(l.distance, 0), sw3dRad(sw3dNum(l.angle, 30)), sw3dNum(l.penumbra, 0.4));
    else light = new THREE.DirectionalLight(color, intensity);
    if (l.position) light.position.set(...sw3dVec(l.position, [0, 5, 5]));
    if (light.target) { light.target.position.set(...sw3dVec(l.target, [0, 0, 0])); s.add(light.target); }
    if (l.shadow && light.shadow) {
      light.castShadow = true;
      light.shadow.mapSize.set(2048, 2048);
      light.shadow.bias = -0.0004;
      light.shadow.normalBias = 0.02;
      if (light.shadow.camera.isOrthographicCamera) {
        const a = sw3dNum(l.shadowArea, 8);
        Object.assign(light.shadow.camera, { left: -a, right: a, top: a, bottom: -a, near: 0.5, far: 60 });
        light.shadow.camera.updateProjectionMatrix();
      }
    }
    s.add(light);
  }
  if (spec.ground) {
    const g = spec.ground, size = sw3dNum(g.size, 60);
    const mat = g.shadowOnly ? new THREE.ShadowMaterial({ opacity: sw3dNum(g.opacity, 0.35) }) : new THREE.MeshStandardMaterial({ color: new THREE.Color(g.color || '#E9E4DA'), roughness: sw3dNum(g.roughness, 0.9) });
    st.disposables.push(mat);
    const ground = new THREE.Mesh(sw3dGeometry(st, new THREE.PlaneGeometry(size, size)), mat);
    ground.rotation.x = -Math.PI / 2;
    ground.position.y = sw3dNum(g.y, 0);
    ground.receiveShadow = true;
    s.add(ground);
  }
  for (const o of spec.objects || []) s.add(sw3dObject(st, o));
  return st;
}

function sw3dDispose(st) {
  if (!st) return;
  for (const d of st.disposables) if (d && d.dispose) d.dispose();
}

/* When a step starts, in film seconds: a word id is when that word is
   spoken, a number is seconds into the scene. */
function sw3dWhen(at, env) {
  if (typeof at === 'number') return env.start + at;
  if (typeof at === 'string') {
    const w = (env.words || []).find(x => x.id === at);
    if (w) return w.start;
  }
  return null;
}

function sw3dPose(st, spec, env) {
  const { time, localTime } = env;
  /* every target starts from its own base */
  const values = new Map();
  values.set('camera', { position: st.cameraBase.position.slice(), target: st.cameraBase.target.slice(), fov: st.cameraBase.fov });
  if (st.orbit) {
    const o = st.orbit, a = sw3dRad(sw3dNum(o.from, 0) + sw3dNum(o.speed, 10) * localTime), r = sw3dNum(o.radius, 7);
    const c = values.get('camera');
    c.position = [c.target[0] + Math.sin(a) * r, c.target[1] + sw3dNum(o.height, 1.5), c.target[2] + Math.cos(a) * r];
  }
  for (const [id, ob] of st.objects) {
    values.set(id, { position: ob.base.position.slice(), rotation: ob.base.rotation.map((r, i) => r + ob.spin[i] * localTime), scale: ob.base.scale.slice(), opacity: ob.base.opacity });
    if (ob.float) {
      const v = values.get(id);
      v.position[1] += sw3dNum(ob.float.amount, 0.12) * Math.sin(localTime * sw3dNum(ob.float.speed, 1.2) * Math.PI * 2 / 2);
    }
  }
  /* the steps, in the order they start, each from where the last left off */
  const steps = (Array.isArray(spec.animate) ? spec.animate : [])
    .map((s, i) => ({ s, i, start: sw3dWhen(s.at, env) }))
    .filter(x => x.start != null)
    .sort((a, b) => a.start - b.start || a.i - b.i);
  for (const { s, start } of steps) {
    if (time < start) continue;
    const v = values.get(String(s.target || 'camera'));
    if (!v) continue;
    const dur = Math.max(0.001, sw3dNum(s.duration, 0.8));
    const p = (SW3D_EASE[s.ease] || SW3D_EASE.easeInOut)(Math.min(1, (time - start) / dur));
    for (const [k, to] of Object.entries(s.to || {})) {
      if (!(k in v)) continue;
      if (Array.isArray(v[k])) {
        const goal = k === 'scale' ? sw3dScale(to) : sw3dVec(to, v[k]);
        v[k] = v[k].map((x, i) => x + (goal[i] - x) * p);
      } else if (typeof to === 'number') {
        v[k] = v[k] + (to - v[k]) * p;
      }
    }
  }
  const c = values.get('camera');
  st.camera.position.set(...c.position);
  st.camera.fov = c.fov;
  st.camera.aspect = env.W / env.H;
  st.camera.updateProjectionMatrix();
  st.camera.lookAt(...c.target);
  for (const [id, ob] of st.objects) {
    const v = values.get(id), n = ob.node;
    n.position.set(...v.position);
    n.rotation.set(sw3dRad(v.rotation[0]), sw3dRad(v.rotation[1]), sw3dRad(v.rotation[2]));
    n.scale.set(...v.scale);
    if (v.opacity !== 1 || ob.faded) {
      ob.faded = v.opacity !== 1;
      n.traverse(m => {
        if (!m.material) return;
        if (m.material.userData.sw3dOpacity == null) m.material.userData.sw3dOpacity = m.material.opacity;
        m.material.transparent = true;
        m.material.opacity = m.material.userData.sw3dOpacity * v.opacity;
      });
    }
    if (n.userData.billboard) n.quaternion.copy(st.camera.quaternion);
  }
}

/* Draws the scene for this frame into the frame's context. Returns false
   (and draws nothing) where there is no three.js or no WebGL. */
SWDraw.scene3d = (ctx, comp, spec, env) => {
  if (!spec || typeof spec !== 'object') return false;
  const renderer = sw3dRenderer(env.W, env.H);
  if (!renderer) {
    if (!SW3D.warned) { SW3D.warned = true; console.warn('scene3d: no three.js or no WebGL on this page; nothing is drawn'); }
    return false;
  }
  /* type set before the page's fonts arrived is set again once they have */
  const key = JSON.stringify(spec) + (typeof document === 'object' && document.fonts ? document.fonts.status : '');
  let st = comp._sw3d;
  /* built again when the spec changes, or while a picture it shows is still loading */
  if (!st || st.key !== key || st.waiting) {
    sw3dDispose(st);
    st = sw3dBuild(spec, renderer, env.W, env.H);
    st.key = key;
    comp._sw3d = st;
  }
  sw3dPose(st, spec, env);
  renderer.setClearColor(0x000000, 0);
  renderer.render(st.scene, st.camera);
  ctx.drawImage(SW3D.canvas, 0, 0, env.W, env.H);
  return true;
};
