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
  let overlay = null, key = null, chunks = [], err = null, fps = 30, encoder = null, record = null;
  /* SW_VIDEO_CODEC narrows the choice to one family ('avc', 'vp09'), for testing */
  const only = window.__videoCodec || '';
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
  const settle = async () => { while (encoder.encodeQueueSize > 24) await new Promise(r => setTimeout(r, 1)); };
  const check = () => { if (err) throw new Error('VideoEncoder: ' + err); };
  return {
    /* Starts the encoder: H.264 where this Chrome has it (the hardware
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
        let last = -1;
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
        encoder.configure(cfg);
        return JSON.stringify({ codec: cfg.codec.startsWith('avc') ? 'avc' : 'vp9', how: cfg.codec + (cfg.hardwareAcceleration ? ' ' + cfg.hardwareAcceleration : '') });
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
    async finish() { await encoder.flush(); check(); encoder.close(); }
  };
})()
