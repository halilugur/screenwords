/* The frame's look: a coarse grid of brightness (27 cells wide) over the
   part the phone shows, the caption strip left out because it changes with
   every word. Two frames whose looks match are the same picture to a viewer. */
(async png => {
  try {
    const src = await createImageBitmap(await (await fetch('data:image/png;base64,' + png)).blob());
    const short = Math.abs(src.height / src.width - 16 / 9) < 0.01;
    const [vx, vy, vw, vh] = short ? [120 / 1080 * src.width, 230 / 1920 * src.height, 840 / 1080 * src.width, 1170 / 1920 * src.height] : [0, 0, src.width, src.height];
    const [cy0, cy1] = short ? [1130 / 1920 * src.height, 1350 / 1920 * src.height] : [0.78 * src.height, src.height];
    const GW = 27, GH = Math.max(1, Math.round(27 * vh / vw)), CS = 4;
    const c = new OffscreenCanvas(GW * CS, GH * CS), o = c.getContext('2d', { willReadFrequently: true });
    o.drawImage(src, vx, vy, vw, vh, 0, 0, GW * CS, GH * CS);
    const px = o.getImageData(0, 0, GW * CS, GH * CS).data, look = [];
    for (let gy = 0; gy < GH; gy++) {
      const y = vy + (gy + 0.5) * vh / GH;
      if (y >= cy0 && y <= cy1) continue;
      for (let gx = 0; gx < GW; gx++) {
        let s = 0, n = 0;
        for (let yy = gy * CS; yy < (gy + 1) * CS; yy++) for (let x = gx * CS; x < (gx + 1) * CS; x++) {
          const i = (yy * GW * CS + x) * 4;
          s += 0.299 * px[i] + 0.587 * px[i + 1] + 0.114 * px[i + 2]; n++;
        }
        look.push(Math.round(s / n));
      }
    }
    return look;
  } catch (e) { return null; }
})
