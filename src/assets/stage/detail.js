/* How much of the captured frame (a PNG, base64) has something on it (0-1).
   Measured on the screenshot, so HTML scenes count as much as canvas
   drawing; the captions are a thin band and barely move it. */
(async png => {
  try {
    const src = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
    /* a Short is judged on what the phone shows clear of YouTube's controls
       (x 120-960, y 230-1400 of 1080 x 1920): the rest is covered anyway */
    const short = Math.abs(src.height / src.width - 16 / 9) < 0.01;
    const [vx, vy, vw, vh] = short ? [120 / 1080 * src.width, 230 / 1920 * src.height, 840 / 1080 * src.width, 1170 / 1920 * src.height] : [0, 0, src.width, src.height];
    const GW = 27, GH = Math.max(1, Math.round(27 * vh / vw)), CS = 8;
    const c = new OffscreenCanvas(GW * CS, GH * CS), o = c.getContext('2d', { willReadFrequently: true });
    o.drawImage(src, vx, vy, vw, vh, 0, 0, GW * CS, GH * CS);
    const px = o.getImageData(0, 0, GW * CS, GH * CS).data;
    const cells = [];
    for (let gy = 0; gy < GH; gy++) for (let gx = 0; gx < GW; gx++) {
      let s = 0, s2 = 0, n = 0;
      for (let y = gy * CS; y < (gy + 1) * CS; y++) for (let x = gx * CS; x < (gx + 1) * CS; x++) {
        const i = (y * GW * CS + x) * 4, l = 0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2];
        s += l; s2 += l * l; n++;
      }
      const m = s / n;
      cells.push({ m, sd: Math.sqrt(Math.max(0, s2 / n - m * m)) });
    }
    /* the backdrop: the most common flat-cell brightness */
    const flat = cells.filter(q => q.sd < 5), hist = new Map();
    for (const q of flat) { const k = Math.round(q.m / 6); hist.set(k, (hist.get(k) || 0) + 1); }
    let bg = null, best = 0;
    for (const [k, v] of hist) if (v > best) { best = v; bg = k * 6; }
    const empty = cells.filter(q => q.sd < 5 && bg !== null && Math.abs(q.m - bg) < 9).length;
    return Math.round((1 - empty / cells.length) * 1000) / 1000;
  } catch (e) { return null; }
})
