/* In-page encoder for the fast render. The canvas is hidden and every page
   background made transparent, so a screenshot holds only the DOM
   overlays; the stage's own markup is the key that says when they change. */
(() => {
  const W = D.width || 1080, H = D.height || 1920;
  const box = document.getElementById('stage-box'), stageEl = document.getElementById('stage');
  const voidColor = getComputedStyle(box).backgroundColor;
  for (const el of [document.documentElement, document.body, box, stageEl]) el.style.background = 'transparent';
  canvas.style.visibility = 'hidden';
  const out = new OffscreenCanvas(W, H), o = out.getContext('2d');
  let overlay = null, key = null, chunks = [], err = null, fps = 30, encoder = null;
  const ms = { draw: 0, key: 0, compose: 0, wait: 0, overlay: 0 };
  const clock = (k, f) => { const a = performance.now(); const r = f(); ms[k] += performance.now() - a; return r; };
  const compose = i => {
    o.fillStyle = voidColor; o.fillRect(0, 0, W, H);
    o.drawImage(canvas, 0, 0, W, H);
    if (overlay) o.drawImage(overlay, 0, 0, W, H);
    const f = new VideoFrame(out, { timestamp: Math.round(i * 1e6 / fps), duration: Math.round(1e6 / fps) });
    encoder.encode(f, { keyFrame: i % (fps * 2) === 0 });
    f.close();
  };
  const settle = async () => { while (encoder.encodeQueueSize > 24) await new Promise(r => setTimeout(r, 1)); };
  const check = () => { if (err) throw new Error('VideoEncoder: ' + err); };
  return {
    async init(rate, kbps) {
      if (typeof VideoEncoder !== 'function' || typeof OffscreenCanvas !== 'function') return null;
      fps = rate;
      const base = { width: W, height: H, bitrate: kbps * 1000, framerate: rate, avc: { format: 'annexb' }, latencyMode: 'quality' };
      for (const codec of ['avc1.640033', 'avc1.4d0033', 'avc1.420033'])
        for (const hardwareAcceleration of ['prefer-hardware', 'no-preference']) {
          const cfg = Object.assign({ codec, hardwareAcceleration }, base);
          const r = await VideoEncoder.isConfigSupported(cfg).catch(() => null);
          if (!r || !r.supported) continue;
          encoder = new VideoEncoder({
            output: ch => { const b = new Uint8Array(ch.byteLength); ch.copyTo(b); chunks.push(b); },
            error: e => { err = String(e && e.message || e); }
          });
          encoder.configure(cfg);
          return codec + ' ' + hardwareAcceleration;
        }
      return null;
    },
    /* frames from..to-1: stops early at a frame whose overlays changed */
    async run(from, to) {
      for (let i = from; i < to; i++) {
        check();
        clock('draw', () => { t = i / fps; safeDraw(); });
        /* an HTML scene changes the picture without changing the markup */
        const html = swHtmlKey();
        const k = clock('key', () => stageEl.innerHTML + html);
        if (k !== key) {
          /* nothing on show over the canvas: no snapshot needed */
          const kin = document.getElementById('kinetic');
          if (!html && !stageEl.querySelector('.show') && !(kin && kin.childElementCount && kin.style.display !== 'none')) {
            if (overlay && overlay.close) overlay.close();
            overlay = null; key = k;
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
      key = stageEl.innerHTML;
      compose(i);
      await settle();
    },
    take() {
      check();
      if (!chunks.length) return '';
      let n = 0; for (const c of chunks) n += c.length;
      const all = new Uint8Array(n); let p = 0;
      for (const c of chunks) { all.set(c, p); p += c.length; }
      chunks = [];
      let s = '';
      for (let i = 0; i < all.length; i += 0x8000) s += String.fromCharCode.apply(null, all.subarray(i, i + 0x8000));
      return btoa(s);
    },
    stats() { return ms; },
    async finish() { await encoder.flush(); check(); encoder.close(); }
  };
})()
