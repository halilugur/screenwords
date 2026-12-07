/* Stills of a video file Chrome has opened (its own page for a media file
   holds one <video>): `open` sizes them, `grab(i)` is frame i as a JPEG. */
({
  /* Returns {count, width, height}: frames of `fps` from `start` for at most
     `duration` seconds, `width` wide at most, the height even. */
  async open(start, duration, fps, width) {
    const v = document.querySelector('video');
    if (!v) throw new Error('Chrome cannot play this file');
    v.muted = true;
    v.pause();
    if (v.readyState < 2) await new Promise((res, rej) => {
      v.addEventListener('loadeddata', res, { once: true });
      v.addEventListener('error', () => rej(new Error('Chrome cannot play this file')), { once: true });
      setTimeout(() => rej(new Error('the video did not load in 20 s')), 20000);
    });
    if (!v.videoWidth) throw new Error('the file has no picture');
    const W = Math.min(width, v.videoWidth), H = 2 * Math.round(v.videoHeight * W / v.videoWidth / 2);
    const seconds = Math.max(0, Math.min(duration, v.duration - start));
    this.v = v; this.start = start; this.fps = fps;
    this.c = new OffscreenCanvas(W, H);
    return JSON.stringify({ count: Math.floor(seconds * fps + 1e-6), width: W, height: H });
  },
  async grab(i) {
    const v = this.v, c = this.c;
    /* a hair past the frame's time, so the frame shown is that one and not the one before */
    const at = this.start + i / this.fps + 0.001;
    if (Math.abs(v.currentTime - at) > 1e-4) {
      await new Promise((res, rej) => {
        v.addEventListener('seeked', res, { once: true });
        setTimeout(() => rej(new Error('the video did not seek to ' + at.toFixed(2) + ' s')), 15000);
        v.currentTime = at;
      });
    }
    c.getContext('2d').drawImage(v, 0, 0, c.width, c.height);
    const bytes = new Uint8Array(await (await c.convertToBlob({ type: 'image/jpeg', quality: 0.9 })).arrayBuffer());
    let s = '';
    for (let j = 0; j < bytes.length; j += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(j, j + 0x8000));
    return btoa(s);
  }
})
