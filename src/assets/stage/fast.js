/* In-page encoder for the render. Each frame is the film's canvas with
   the DOM overlays (captions, titles, HTML scenes) laid over it.

   Where this Chrome can paint an element into a canvas (drawElementImage,
   in the pinned Chrome), the overlays are drawn here, in the page, straight
   after the browser has painted them: no picture leaves the page, and a
   frame of an HTML scene costs a paint instead of a screenshot.

   Elsewhere the canvas is hidden and every page background made
   transparent, so a screenshot holds only the overlays, and the caller
   takes one whenever run() asks for it. Either way the stage's own markup
   and the HTML scenes' time are the key that says when the overlays change. */
(() => {
  const W = D.width || 1080, H = D.height || 1920;
  const box = document.getElementById('stage-box'), stageEl = document.getElementById('stage');
  const voidColor = getComputedStyle(box).backgroundColor;
  for (const el of [document.documentElement, document.body, box, stageEl]) el.style.background = 'transparent';
  canvas.style.visibility = 'hidden';
  const out = new OffscreenCanvas(W, H), o = out.getContext('2d', { willReadFrequently: window.__cpuOut === true });
  let overlay = null, key = null, chunks = [], err = null, fps = 30, encoder = null, record = null;
  /* the encoder's settings, once chosen, and the first frame of the part being encoded */
  let chosen = null, first = 0;
  /* The canvas the overlays are painted into, when this Chrome can: the
     stage becomes its child, laid out as before and drawn only on request. */
  let easel = null, easelCtx = null;
  /* The paint is asked for at the start of a new frame of the browser's
     rendering, so what it paints is the stage as it stands now: asked for
     in the middle of one, it could be handed the picture from before. */
  const painted = () => new Promise((res, rej) => {
    const late = setTimeout(() => rej(new Error('the page did not paint')), 3000);
    window.__nextFrame(() => {
      easel.onpaint = () => {
        clearTimeout(late);
        easel.onpaint = null;
        try { easelCtx.clearRect(0, 0, W, H); easelCtx.drawElementImage(stageEl, 0, 0); res(); } catch (e) { rej(e); }
      };
      easel.requestPaint();
    });
  });
  const setUpEasel = async () => {
    if (window.__overlays === 'screenshot' || typeof CanvasRenderingContext2D.prototype.drawElementImage !== 'function') return false;
    /* a scene in CSS 3D is drawn right only by the browser's compositor: this film is screenshotted */
    if (swHtmlNeedsCompositor(D.components)) { window.__easelError = 'a scene uses CSS 3D or a backdrop filter'; return false; }
    const made = document.createElement('canvas');
    if (typeof made.requestPaint !== 'function') return false;
    made.setAttribute('content', 'drawable');
    made.width = W; made.height = H;
    made.style.cssText = 'position:absolute;left:0;top:0;width:' + W + 'px;height:' + H + 'px;';
    box.insertBefore(made, stageEl);
    made.appendChild(stageEl);
    stageEl.setAttribute('drawable', '');
    /* inside a canvas the stage has nothing to stretch to: it is told its size */
    const was = stageEl.style.cssText;
    stageEl.style.cssText += ';inset:auto;left:0;top:0;width:' + W + 'px;height:' + H + 'px;';
    /* Drawn by the processor, whose rounding is the same on every run. The graphics card is
       some three times faster and now and then rounds a few pixels of a moving element the
       other way: SW_OVERLAYS=gpu takes that trade. */
    easel = made; easelCtx = made.getContext('2d', { willReadFrequently: window.__overlays !== 'gpu' });
    try {
      safeDraw();
      const r = stageEl.getBoundingClientRect();
      if (Math.round(r.width) !== W || Math.round(r.height) !== H) throw new Error('the stage is ' + r.width + 'x' + r.height + ' in the canvas');
      await painted();
      return true;
    } catch (e) {
      /* as it was: the screenshots take over */
      box.insertBefore(stageEl, made);
      made.remove();
      stageEl.removeAttribute('drawable');
      stageEl.style.cssText = was;
      easel = easelCtx = null;
      window.__easelError = String(e && e.message || e);
      return false;
    }
  };
  /* SW_VIDEO_CODEC narrows the choice to one family ('avc', 'vp09'), for testing */
  const only = window.__videoCodec || '';
  const ms = { draw: 0, key: 0, compose: 0, wait: 0, overlay: 0, paints: 0 };
  const clock = (k, f) => { const a = performance.now(); const r = f(); ms[k] += performance.now() - a; return r; };
  const compose = i => {
    o.fillStyle = voidColor; o.fillRect(0, 0, W, H);
    o.drawImage(canvas, 0, 0, W, H);
    if (overlay) o.drawImage(overlay, 0, 0, W, H);
    /* a fingerprint of every frame as it goes to the encoder, when asked for (SW_RENDER_STATS):
       two renders of one film must agree on all of them, whatever the encoder then does */
    if (window.__prints) {
      const px = o.getImageData(0, 0, W, H).data;
      let h = 2166136261;
      for (let k = 0; k < px.length; k += 13) h = Math.imul(h ^ px[k], 16777619);
      window.__prints.push(h >>> 0);
    }
    const f = new VideoFrame(out, { timestamp: Math.round(i * 1e6 / fps), duration: Math.round(1e6 / fps) });
    encoder.encode(f, { keyFrame: (i - first) % (fps * 2) === 0 });
    f.close();
  };
  const join = list => {
    let n = 0; for (const c of list) n += c.length;
    const all = new Uint8Array(n); let p = 0;
    for (const c of list) { all.set(c, p); p += c.length; }
    return all;
  };
  const base64 = bytes => {
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(s);
  };
  /* The stage's markup without the HTML scenes' own layer: a scene's host carries the film's
     time in its style on every frame, and what a scene looks like is swHtmlKey's to say. */
  const markup = () => {
    const layer = stageEl.querySelector('.sw-html-layer');
    return layer ? stageEl.innerHTML.replace(layer.outerHTML, '') : stageEl.innerHTML;
  };
  const settle = async () => { while (encoder.encodeQueueSize > 24) await new Promise(r => setTimeout(r, 1)); };
  const check = () => { if (err) throw new Error('VideoEncoder: ' + err); };
  return {
    /* Chooses the encoder: H.264 where this Chrome has it (the hardware
       encoder first), else VP9, which every Chrome has. Returns
       {codec: 'avc' | 'vp9', how} or null when nothing can encode. */
    async init(rate, kbps) {
      if (typeof VideoEncoder !== 'function' || typeof OffscreenCanvas !== 'function') return null;
      fps = rate;
      const base = { width: W, height: H, bitrate: kbps * 1000, framerate: rate, latencyMode: 'quality' };
      const tries = [];
      for (const codec of ['avc1.640033', 'avc1.4d0033', 'avc1.420033'])
        for (const hardwareAcceleration of ['prefer-hardware', 'no-preference'])
          /* frames as the MP4 holds them: each NAL unit behind its length */
          tries.push(Object.assign({ codec, hardwareAcceleration, avc: { format: 'avc' } }, base));
      tries.push(Object.assign({ codec: 'vp09.00.41.08' }, base));
      for (const cfg of tries) {
        if (only && !cfg.codec.startsWith(only)) continue;
        const r = await VideoEncoder.isConfigSupported(cfg).catch(() => null);
        if (!r || !r.supported) continue;
        chosen = cfg;
        const inPage = await setUpEasel();
        return JSON.stringify({ codec: cfg.codec.startsWith('avc') ? 'avc' : 'vp9', how: cfg.codec + (cfg.hardwareAcceleration ? ' ' + cfg.hardwareAcceleration : '') + (inPage ? ', overlays painted in the page' : ', overlays by screenshot' + (window.__easelError ? ' (' + window.__easelError + ')' : '')) });
      }
      return null;
    },
    /* Opens a part of the film at frame `from`: an encoder of its own, so
       the part starts on a frame a player can start from and is encoded the
       same whatever was encoded before it, or beside it on another page. */
    begin(from) {
      let last = -1;
      first = from; record = null; chunks = [];
      if (window.__prints) window.__prints = [];
      encoder = new VideoEncoder({
        output: (ch, meta) => {
          /* the MP4 is written in the order frames arrive: one that comes out of turn would be shown out of turn */
          if (ch.timestamp <= last) err = 'frames came out of order';
          last = ch.timestamp;
          const b = new Uint8Array(5 + ch.byteLength);
          new DataView(b.buffer).setUint32(0, ch.byteLength);
          b[4] = ch.type === 'key' ? 1 : 0;
          ch.copyTo(b.subarray(5));
          chunks.push(b);
          const d = meta && meta.decoderConfig && meta.decoderConfig.description;
          if (d && !record) record = new Uint8Array(d.buffer ? d.buffer.slice(d.byteOffset, d.byteOffset + d.byteLength) : d);
        },
        error: e => { err = String(e && e.message || e); }
      });
      encoder.configure(chosen);
      return true;
    },
    /* frames from..to-1: stops early at a frame whose overlays changed */
    async run(from, to) {
      for (let i = from; i < to; i++) {
        check();
        clock('draw', () => { t = i / fps; safeDraw(); });
        /* an HTML scene changes the picture without changing the markup */
        const html = swHtmlKey();
        const k = clock('key', () => markup() + html);
        if (k !== key) {
          /* nothing on show over the canvas: no snapshot needed */
          const kin = document.getElementById('kinetic');
          if (!html && !stageEl.querySelector('.show') && !(kin && kin.childElementCount && kin.style.display !== 'none')) {
            if (overlay && overlay.close) overlay.close();
            overlay = null; key = k;
          } else if (easel) {
            const a = performance.now(); await painted(); ms.overlay += performance.now() - a; ms.paints++;
            overlay = easel; key = k;
          } else return { next: i, need: true };
        }
        clock('compose', () => compose(i));
        const a = performance.now(); await settle(); ms.wait += performance.now() - a;
      }
      return { next: to, need: false };
    },
    async overlay(i, png) {
      const blob = await (await fetch('data:image/png;base64,' + png)).blob();
      if (overlay && overlay.close) overlay.close();
      overlay = await createImageBitmap(blob);
      key = markup() + swHtmlKey();
      compose(i);
      await settle();
    },
    /* What was encoded since the last call, base64: each frame as its
       length (4 bytes), 1 for a frame a player can start from, its bytes. */
    take() {
      check();
      if (!chunks.length) return '';
      const all = join(chunks);
      chunks = [];
      return base64(all);
    },
    /* H.264's decoder configuration record (avcC), base64, once a frame is out. */
    record() { return record ? base64(record) : ''; },
    stats() { return ms; },
    /* the fingerprints of the part's frames */
    prints() { return JSON.stringify(window.__prints || []); },
    /* Closes the part: every frame of it is out after this. */
    async finish() { await encoder.flush(); check(); encoder.close(); encoder = null; }
  };
})()
