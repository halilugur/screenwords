/* HTML scenes: a component drawn by the browser instead of by canvas code.
   An `htmlOverlay_<slug>` component carries `params.html` and `params.css`;
   they are laid over the canvas in a 1080-wide box (the drawing space every
   other component uses) and scaled with the stage, so type, flexbox, grid,
   SVG and CSS animation are all available to a scene.

   Time belongs to the film, not to the browser: nothing plays by itself.
   On every frame each CSS animation in the scene is paused and set to where
   the film is, so the same frame always looks the same — in the editor, in
   the exported player and in every frame of a render.

   - An animation runs from the moment its scene starts.
   - An element with `data-at="w12"` is hidden until that word is spoken; its
     animations (and those of everything inside it) run from that word.
     `data-until="w20"` hides it again from that word on.
   - `--t` (seconds into the scene), `--p` (0..1 through it) and, on a
     `data-at` element, `--since` (seconds since its word) are set as custom
     properties for `calc()`.
   - `--paper`, `--ink`, `--accent`, `--accent2`, `--accent-ink` are the
     theme's colours.

   The browser's default styles are removed first: a heading, a <b>, a list
   or a button looks like plain text until the scene's CSS says otherwise.
   Scripts in the markup do not run and CSS transitions are switched off:
   both would make a frame depend on what was shown before it. Motion that
   CSS cannot carry comes as `params.timeline`: a GSAP timeline built once and
   seeked to the film's time on every frame (swHtmlTimeline, below). */

const SW_HTML_PREFIX = 'htmlOverlay_';
/* Every scene starts from the same sheet: the browser's own styles removed
   (SW_RESET_CSS), the frame-sized box, the theme's type and colour,
   hidden-until-spoken, and no transitions. */
const SW_HTML_BASE = SW_RESET_CSS + '\n:host { all: initial; position: absolute; left: 0; top: 0; display: block; overflow: hidden; transform-origin: 0 0;'
  + ' color: var(--ink); font-family: "Space Grotesk", "Montserrat", sans-serif; font-size: 40px; line-height: 1.2; }'
  + ' *, ::before, ::after { transition: none !important; }'
  + ' [data-at]:not(.on), [data-until].off { visibility: hidden; }';

const SW_HTML_THEME = [['paper', '--paper'], ['ink', '--ink'], ['accent', '--accent'], ['accent2', '--accent2'], ['accentInk', '--accent-ink']];

/* What the HTML scenes on show look like, as a string: the same on two
   frames exactly when the scenes are the same picture on both, empty when
   none is on show. A renderer that paints the DOM only when it changes
   reads this, because seeking an animation changes the picture without
   changing the markup. It holds, for every scene on show, its source, which
   of its elements have come in or gone, where each of its animations is
   (one that has run out stays where it ended) and — only for a scene whose
   CSS reads the film's time (--t, --p, --since) — the time itself. */
let swHtmlFrame = '';
function swHtmlKey() { return swHtmlFrame; }
const SW_HTML_READS_TIME = /var\(\s*--(t|p|since)\b/;
/* What only the browser's compositor draws right: faces sorted by their
   depth (preserve-3d), a face hidden when it turns away
   (backface-visibility), and what lies behind an element taken into it
   (backdrop-filter). Painting a scene straight into a canvas keeps their
   shapes and loses exactly these. */
const SW_HTML_NEEDS_COMPOSITOR = /preserve-3d|backface-visibility|backdrop-filter/;
/* Whether any HTML scene among `comps` needs the compositor: a renderer
   that paints the overlays itself takes screenshots of such a film instead. */
function swHtmlNeedsCompositor(comps) {
  return (comps || []).some(c => c && String(c.componentId || '').indexOf(SW_HTML_PREFIX) === 0
    && SW_HTML_NEEDS_COMPOSITOR.test(String((c.params && c.params.css) || '') + String((c.params && c.params.html) || '')));
}

/* A scene's caption tones from its captionColor (#RRGGBB): the spoken word in the colour itself, the other
   words in a light tint of it and the caption band in a dark shade of it, so the captions read as part of the
   scene (Halil, 4 Dec 2026: "ikisini birlikte"). The band is the scene's own `.band`, painted with
   `var(--caption-band, …)`; swHtmlOverlays sets --caption-band, --caption-base and --caption-word on the scene. */
function swMixHex(hex, toward, share) {
  const m = /^#?([0-9a-f]{6})/i.exec(String(hex || ''));
  if (!m) return null;
  const a = parseInt(m[1], 16), b = parseInt(toward.slice(1), 16);
  const ch = (v, sh) => (v >> sh) & 255;
  const mix = sh => Math.round(ch(a, sh) * (1 - share) + ch(b, sh) * share);
  return '#' + [16, 8, 0].map(sh => mix(sh).toString(16).padStart(2, '0')).join('').toUpperCase();
}
function swCaptionTones(hex) {
  const word = swMixHex(hex, '#000000', 0);
  return word ? { word, base: swMixHex(hex, '#FFFFFF', 0.72), band: swMixHex(hex, '#000000', 0.8) } : null;
}

/* The colour the spoken caption word takes while a scene is on show: the topmost
   active HTML scene's `params.captionColor`, so the captions follow each scene's
   palette (Halil, 4 Dec 2026: "caption rengini içeriğe uydurmamız gerekiyor").
   null when no active scene sets one (the caption component's own colour stays). */
function swSceneCaptionColor(comps, time) {
  let best = null;
  for (const c of comps || []) {
    if (!c.componentId || c.componentId.indexOf(SW_HTML_PREFIX) !== 0 || time < c.start || time > c.end) continue;
    if (!c.params || !c.params.captionColor) continue;
    if (!best || (Number(c.zIndex) || 0) >= (Number(best.zIndex) || 0)) best = c;
  }
  return best ? String(best.params.captionColor) : null;
}

/* Lays out and seeks every HTML scene active at `time`. `canvas` is the
   stage canvas; the scenes sit directly over it, under the page's captions.
   env: { words, theme }. */
function swHtmlOverlays(canvas, comps, time, env) {
  if (typeof document === 'undefined' || !canvas || !canvas.parentNode) return;
  env = env || {};
  const all = (comps || []).filter(c => c.componentId && c.componentId.indexOf(SW_HTML_PREFIX) === 0);
  let layer = canvas.parentNode.querySelector(':scope > .sw-html-layer');
  if (!all.length && !layer) return;
  if (!layer) {
    layer = document.createElement('div');
    layer.className = 'sw-html-layer';
    /* Its own stacking context at the bottom of the page's overlays: a scene's zIndex orders scenes
       among themselves and never lifts one over the captions, title or chapter laid over the film
       (scenes with zIndex 3–9 hid the editor's captions, 4 Dec 2026). */
    layer.style.cssText = 'position:absolute;inset:0;overflow:hidden;pointer-events:none;z-index:1;isolation:isolate;';
    canvas.insertAdjacentElement('afterend', layer);
  }
  const words = env.words || [];
  const startOf = id => { const w = words.find(x => x.id === id); return w ? w.start : null; };
  const theme = env.theme || {};
  const box = layer.getBoundingClientRect();
  const W = 1080, H = box.width > 0 ? Math.round(W * box.height / box.width) : 1920;
  const hosts = new Map();
  for (const host of Array.from(layer.children)) hosts.set(host.dataset.htmlOverlay, host);
  const active = all.filter(c => time >= c.start && time <= c.end);
  for (const [id, host] of hosts) {
    if (!all.some(c => c.id === id)) host.remove();
    else if (!active.some(c => c.id === id)) host.style.display = 'none';
  }
  const looks = [];
  for (const c of active) {
    const p = c.params || {};
    let host = hosts.get(c.id);
    if (!host) {
      host = document.createElement('div');
      host.dataset.htmlOverlay = c.id;
      host.attachShadow({ mode: 'open' });
      layer.appendChild(host);
    }
    const source = String(p.css || '') + '\u0000' + String(p.html || '') + '\u0000' + String(p.timeline || '') + '\u0000' + JSON.stringify(p.vars || {});
    const local = time - c.start, dur = Math.max(0.01, c.end - c.start);
    if (host._swSource !== source) {
      host._swSource = source;
      host._swVersion = (host._swVersion || 0) + 1;
      host._swReadsTime = SW_HTML_READS_TIME.test(source);
      const style = document.createElement('style');
      style.textContent = SW_HTML_BASE + '\n' + String(p.css || '');
      const body = document.createElement('template');
      body.innerHTML = String(p.html || '');
      host.shadowRoot.replaceChildren(style, body.content);
      host._swTl = swHtmlTimeline(host, p, { duration: dur, start: c.start, startOf, W, H });
    }
    const s = host.style;
    s.display = 'block';
    s.width = W + 'px';
    s.height = H + 'px';
    s.transform = 'scale(' + (box.width > 0 ? box.width / W : 1) + ')';
    s.zIndex = String(Math.round(Number(c.zIndex) || 0));
    s.setProperty('--t', local.toFixed(4));
    s.setProperty('--p', Math.min(1, local / dur).toFixed(4));
    for (const [key, name] of SW_HTML_THEME) if (theme[key]) s.setProperty(name, theme[key]);
    const tones = swCaptionTones(p.captionColor);
    for (const [k, name] of [['band', '--caption-band'], ['base', '--caption-base'], ['word', '--caption-word']]) {
      if (tones) s.setProperty(name, tones[k]); else s.removeProperty(name);
    }
    /* what this scene looks like now, for swHtmlKey */
    const look = [c.id, host._swVersion, s.zIndex, s.transform, host._swReadsTime ? time.toFixed(4) : ''];
    /* spoken-word gates */
    const root = host.shadowRoot;
    for (const el of root.querySelectorAll('[data-at], [data-until]')) {
      const from = el.dataset.at ? startOf(el.dataset.at) : c.start;
      const to = el.dataset.until ? startOf(el.dataset.until) : null;
      const on = from != null && time >= from, off = to != null && time >= to;
      el.classList.toggle('on', on);
      el.classList.toggle('off', off);
      look.push(on ? (off ? 2 : 1) : 0);
      if (el.dataset.at) el.style.setProperty('--since', (from == null ? -1 : time - from).toFixed(4));
    }
    /* every animation is where the film is, not where the clock is */
    for (const a of (root.getAnimations ? root.getAnimations() : [])) {
      const target = a.effect && a.effect.target;
      const gate = target && target.closest ? target.closest('[data-at]') : null;
      const from = gate ? startOf(gate.dataset.at) : c.start;
      a.pause();
      a.currentTime = from == null ? 0 : Math.max(0, time - from) * 1000;
      /* where it is within its run: the same before it starts and after it ends */
      const at = a.effect && a.effect.getComputedTiming ? a.effect.getComputedTiming() : null;
      look.push(at ? at.currentIteration + ':' + (at.progress == null ? 'x' : at.progress.toFixed(5)) : a.currentTime);
    }
    /* a GSAP timeline is where the film is, too: seeked, never played */
    if (host._swTl) {
      host._swTl.seek(Math.max(0, local), false);
      look.push('gsap' + local.toFixed(4));
    }
    looks.push(look.join(','));
  }
  swHtmlFrame = looks.join('|');
}

/* A scene's GSAP timeline (params.timeline): a function body run once when the scene is built, as
   (root, gsap, ctx) => timeline, where root is the scene's shadow root and ctx is
   { duration (seconds the scene is on show), at(wordId) (seconds into the scene when that word is
   spoken, 0 before the scene), vars (params.vars), width, height }. It returns a paused timeline;
   every frame then seeks it to the film's time, so a frame is the same however it is reached (the
   way HyperFrames seeks its compositions; its registry blocks port over with their timeline code).
   Tweens outside the returned timeline would run on GSAP's own clock: the ticker is put to sleep. */
function swHtmlTimeline(host, p, ctx) {
  if (!p.timeline || typeof gsap === 'undefined') return null;
  const at = id => { const s = ctx.startOf(id); return s == null ? 0 : Math.max(0, s - ctx.start); };
  /* Anything random in the timeline (gsap.utils.random, "random(…)" values, a block's own jitter) is drawn while it
     is built, from a generator seeded by the scene's id: the same film renders the same twice. */
  let seed = 2166136261;
  for (const ch of String(host.dataset.htmlOverlay || '')) seed = Math.imul(seed ^ ch.charCodeAt(0), 16777619) >>> 0;
  const seeded = () => {
    seed = (seed + 0x6D2B79F5) >>> 0;
    let x = seed;
    x = Math.imul(x ^ (x >>> 15), x | 1);
    x ^= x + Math.imul(x ^ (x >>> 7), x | 61);
    return ((x ^ (x >>> 14)) >>> 0) / 4294967296;
  };
  const chance = Math.random;
  let tl = null;
  Math.random = seeded;
  try {
    tl = new Function('root', 'gsap', 'ctx', String(p.timeline))(host.shadowRoot, gsap,
      { duration: ctx.duration, at, vars: p.vars || {}, width: ctx.W, height: ctx.H });
  } catch (e) {
    host._swTlError = String(e && e.message || e);
    if (typeof console !== 'undefined') console.error('htmlOverlay timeline:', host._swTlError);
  } finally {
    Math.random = chance;
  }
  if (gsap.ticker && gsap.ticker.sleep) gsap.ticker.sleep();
  if (!tl || typeof tl.seek !== 'function') return null;
  tl.pause();
  return tl;
}
