/* Sound in the page: an audio file (the film's own track, as the player
   embeds it, or bytes fed in) decoded, handed out as samples, taken back
   levelled, encoded (AAC where this Chrome has it, else Opus) and decoded
   again so the result can be measured. */
(() => {
  const RATE = 48000;
  /* 'source': the film's sound; 'target': what to encode; 'decoded': the encoded sound, heard back */
  const held = {};
  let packets = [], coded = null, fed = [];
  const base64 = bytes => {
    let s = '';
    for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
    return btoa(s);
  };
  const bytesOf = text => {
    const bin = atob(text), out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  };
  const drained = async q => { while (q.encodeQueueSize > 8 || q.decodeQueueSize > 8) await new Promise(r => setTimeout(r, 1)); };
  return {
    /* The next piece of an audio file to decode (base64). */
    feed(text) { fed.push(bytesOf(text)); return true; },
    /* Decodes the file fed in — or, with nothing fed, the film's own sound —
       at 48 kHz, one channel or two. Returns {channels, rate, frames}, or
       null when there is nothing to decode. */
    async decode() {
      let bytes;
      if (fed.length) {
        bytes = await new Blob(fed).arrayBuffer();
        fed = [];
      } else if (typeof D !== 'undefined' && D.audioData) bytes = await (await fetch(D.audioData)).arrayBuffer();
      else return null;
      const sound = await new OfflineAudioContext(2, 1, RATE).decodeAudioData(bytes);
      const channels = [];
      for (let c = 0; c < Math.min(2, sound.numberOfChannels); c++) channels.push(sound.getChannelData(c));
      held.source = channels;
      return JSON.stringify({ channels: channels.length, rate: RATE, frames: sound.length });
    },
    /* `count` frames of a held sound from `from`, as interleaved 16-bit
       samples (base64), each sample times `scale` first. */
    read(which, from, count, scale) {
      const channels = held[which], n = Math.max(0, Math.min(count, channels[0].length - from));
      const out = new Int16Array(n * channels.length);
      for (let c = 0; c < channels.length; c++) {
        const data = channels[c];
        for (let i = 0; i < n; i++) out[i * channels.length + c] = Math.round(Math.max(-1, Math.min(1, data[from + i] * scale)) * 32767);
      }
      return base64(new Uint8Array(out.buffer));
    },
    /* Makes room for the sound to encode. */
    begin(channels, frames) {
      held.target = [];
      for (let c = 0; c < channels; c++) held.target.push(new Float32Array(frames));
      return true;
    },
    /* Interleaved 16-bit samples (base64) into the sound to encode, from frame `at`. */
    put(text, at) {
      const data = new Int16Array(bytesOf(text).buffer), channels = held.target;
      for (let i = 0, n = data.length / channels.length; i < n; i++)
        for (let c = 0; c < channels.length; c++) channels[c][at + i] = data[i * channels.length + c] / 32767;
      return true;
    },
    /* Encodes the sound. Returns {codec: 'aac' | 'opus', packets, packetSamples,
       bitrate, preSkip, config (base64: AAC's AudioSpecificConfig, or '')} or null. */
    async encode() {
      if (typeof AudioEncoder !== 'function') return null;
      const channels = held.target, frames = channels[0].length;
      const bitrate = Math.min(192000, 96000 * channels.length);
      const tries = [
        { codec: 'mp4a.40.2', sampleRate: RATE, numberOfChannels: channels.length, bitrate, aac: { format: 'aac' } },
        { codec: 'opus', sampleRate: RATE, numberOfChannels: channels.length, bitrate, opus: { format: 'opus' } }
      ];
      for (const cfg of tries) {
        if (window.__audioCodec && !cfg.codec.startsWith(window.__audioCodec)) continue;
        const r = await AudioEncoder.isConfigSupported(cfg).catch(() => null);
        if (!r || !r.supported) continue;
        let err = null, config = null;
        packets = [];
        const encoder = new AudioEncoder({
          output: (ch, meta) => {
            const b = new Uint8Array(ch.byteLength);
            ch.copyTo(b);
            packets.push(b);
            if (meta && meta.decoderConfig && !config) config = meta.decoderConfig;
          },
          error: e => { err = String(e && e.message || e); }
        });
        encoder.configure(cfg);
        const STEP = RATE;
        for (let at = 0; at < frames; at += STEP) {
          const n = Math.min(STEP, frames - at), data = new Float32Array(n * channels.length);
          for (let c = 0; c < channels.length; c++) data.set(channels[c].subarray(at, at + n), c * n);
          const piece = new AudioData({ format: 'f32-planar', sampleRate: RATE, numberOfFrames: n, numberOfChannels: channels.length, timestamp: Math.round(at * 1e6 / RATE), data });
          encoder.encode(piece);
          piece.close();
          await drained(encoder);
          if (err) throw new Error('AudioEncoder: ' + err);
        }
        await encoder.flush();
        encoder.close();
        if (err) throw new Error('AudioEncoder: ' + err);
        const aac = cfg.codec !== 'opus';
        const d = config && config.description;
        const description = d ? new Uint8Array(d.buffer ? d.buffer.slice(d.byteOffset || 0, (d.byteOffset || 0) + d.byteLength) : d) : null;
        coded = { codec: cfg.codec, channels: channels.length, description };
        /* Opus says in its header how many samples a decoder drops at the
           start (it does so itself, in hear() too); 312 when there is no header. */
        const preSkip = aac ? 0 : description && description.length >= 12 ? description[10] | description[11] << 8 : 312;
        return JSON.stringify({ codec: aac ? 'aac' : 'opus', packets: packets.length, packetSamples: aac ? 1024 : 960, bitrate, preSkip, config: aac && description ? base64(description) : '' });
      }
      return null;
    },
    /* The encoded packets `from`..`to`, base64: each behind its length (4 bytes). */
    take(from, to) {
      const list = packets.slice(from, to);
      let n = 0; for (const p of list) n += 4 + p.length;
      const all = new Uint8Array(n), view = new DataView(all.buffer);
      let at = 0;
      for (const p of list) { view.setUint32(at, p.length); all.set(p, at + 4); at += 4 + p.length; }
      return base64(all);
    },
    /* Decodes the encoded packets as a player would, without dropping the
       lead-in: the held 'decoded' sound. Returns its length in frames. */
    async hear() {
      const parts = [];
      let err = null, total = 0;
      const decoder = new AudioDecoder({
        output: piece => {
          const n = piece.numberOfFrames, rows = [];
          for (let c = 0; c < coded.channels; c++) {
            const row = new Float32Array(n);
            piece.copyTo(row, { planeIndex: c, format: 'f32-planar' });
            rows.push(row);
          }
          parts.push(rows); total += n;
          piece.close();
        },
        error: e => { err = String(e && e.message || e); }
      });
      const cfg = { codec: coded.codec, sampleRate: RATE, numberOfChannels: coded.channels };
      if (coded.description) cfg.description = coded.description;
      decoder.configure(cfg);
      const samples = coded.codec === 'opus' ? 960 : 1024;
      for (let i = 0; i < packets.length; i++) {
        decoder.decode(new EncodedAudioChunk({ type: 'key', timestamp: Math.round(i * samples * 1e6 / RATE), duration: Math.round(samples * 1e6 / RATE), data: packets[i] }));
        if (i % 64 === 0) await drained(decoder);
        if (err) throw new Error('AudioDecoder: ' + err);
      }
      await decoder.flush();
      decoder.close();
      if (err) throw new Error('AudioDecoder: ' + err);
      held.decoded = [];
      for (let c = 0; c < coded.channels; c++) {
        const all = new Float32Array(total);
        let at = 0;
        for (const rows of parts) { all.set(rows[c], at); at += rows[c].length; }
        held.decoded.push(all);
      }
      return total;
    }
  };
})()
