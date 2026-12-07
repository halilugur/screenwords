/* The player page as a stage: sized to the frame, its own controls hidden,
   drawn only when asked. Shared by the MP4 render (every frame, encoded)
   and preview_frames (a few frames, measured). */
({
  /* The frame's size, with the player's fit() off: it resizes the stage to
     the window on every resize (leaving room for its controls); the stage
     sizes it itself. */
  size() {
    removeEventListener('resize', fit);
    return JSON.stringify({ w: D.width || 1080, h: D.height || 1920 });
  },
  pin() {
    /* The player redraws on every animation frame; here frames are drawn
       only when asked, so stop its loop (it would redraw the whole scene
       60 times a second behind the render's back). */
    cancelAnimationFrame(raf);
    /* the browser's own, kept for whoever must wait for a frame of its rendering */
    window.__nextFrame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = () => 0;
    const W = D.width || 1080, H = D.height || 1920;
    const box = document.getElementById('stage-box');
    document.documentElement.style.overflow = 'hidden';
    document.body.style.margin = '0';
    /* no CSS transitions: one would carry the stage from its old size, and
       a caption mid-fade would depend on capture timing */
    const still = document.createElement('style');
    still.textContent = '*, *::before, *::after { transition: none !important; }';
    document.head.appendChild(still);
    for (const [k, v] of [['position', 'fixed'], ['left', '0'], ['top', '0'], ['width', W + 'px'], ['height', H + 'px'],
      ['max-width', 'none'], ['max-height', 'none'], ['transform', 'none'], ['border-radius', '0'], ['box-shadow', 'none'], ['z-index', '2147483647']])
      box.style.setProperty(k, v, 'important');
    /* the player's own overlay scale, for the frame's size */
    swSetStageScale(box, W, H, 340, 604);
    ['play-overlay', 'hint', 'bar', 'hdr'].forEach(id => {
      const el = document.getElementById(id);
      if (el) el.style.display = 'none';
    });
    resizeCanvas();
    safeDraw();
    const r = box.getBoundingClientRect();
    if (Math.round(r.width) !== W || Math.round(r.height) !== H || r.left !== 0 || r.top !== 0 || canvas.width !== W || canvas.height !== H)
      throw new Error('stage is ' + r.width + 'x' + r.height + ' at ' + r.left + ',' + r.top + ', canvas ' + canvas.width + 'x' + canvas.height + ', not the ' + W + 'x' + H + ' frame');
    return JSON.stringify({ width: W, height: H, duration: D.duration || 0 });
  },
  /* Every face the page carries is loaded before the first frame, not just
     the ones on show now: a face is otherwise fetched the first time a
     weight or a letter needs it, and the frames until it arrives are set
     in the fallback face — which frames, depends on how fast they are drawn. */
  async fonts() {
    if (document.fonts) {
      await Promise.all([...document.fonts].map(face => face.load().catch(() => null)));
      await document.fonts.ready;
    }
    t = 12; safeDraw();
    return true;
  },
  /* Pictures load after the first draw that asks for them; a frame drawn
     before that would show an empty box. Ask for every image a component's
     params name and wait for them (a broken one is not waited on for long). */
  async pictures() {
    const found = new Set();
    const walk = v => {
      if (typeof v === 'string') { if (/^data:image\//.test(v) || (v.length < 2000 && /\.(png|jpe?g|webp|gif|svg)([?#].*)?$/i.test(v))) found.add(v); }
      else if (Array.isArray(v)) v.forEach(walk);
      else if (v && typeof v === 'object') Object.values(v).forEach(walk);
    };
    (D.components || []).forEach(c => walk(c.params));
    if (typeof getImage !== 'function' || typeof imgCache !== 'object') return 0;
    found.forEach(src => getImage(src));
    await this.loaded(8000);
    safeDraw();
    return found.size;
  },
  /* Waits for the images asked for so far, then draws again. */
  async loaded(ms) {
    const pending = Object.values(typeof imgCache === 'object' ? imgCache : {}).filter(i => !i.complete);
    if (!pending.length) return true;
    await Promise.race([Promise.all(pending.map(i => new Promise(r => { i.addEventListener('load', r); i.addEventListener('error', r); }))), new Promise(r => setTimeout(r, ms))]);
    safeDraw();
    return true;
  }
})
