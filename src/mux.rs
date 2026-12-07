//! Writing an MP4 file: encoded picture and sound in, one playable file out.
//!
//! The render's frames arrive already encoded (H.264 or VP9 from Chrome's
//! VideoEncoder) and so does its sound (AAC or Opus from its AudioEncoder);
//! what is left is the container (ISO/IEC 14496-12). [`Writer`] spools the
//! picture to disk as it comes, so a long film never sits in memory, and
//! `finish` writes the file with its index first ("fast start": a player
//! or a browser can begin before the whole file is there) and picture and
//! sound interleaved a second at a time.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// How the picture is encoded.
#[derive(Clone, Debug, PartialEq)]
pub enum VideoCodec {
    /// H.264; the bytes are the decoder's configuration record (avcC).
    Avc(Vec<u8>),
    /// VP9, profile 0, 8 bits.
    Vp9,
}

#[derive(Clone, Debug)]
pub struct Video {
    pub codec: VideoCodec,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
}

/// How the sound is encoded.
#[derive(Clone, Debug, PartialEq)]
pub enum AudioCodec {
    /// AAC; the bytes are its AudioSpecificConfig.
    Aac(Vec<u8>),
    Opus,
}

#[derive(Clone, Debug)]
pub struct Audio {
    pub codec: AudioCodec,
    pub rate: u32,
    pub channels: u16,
    /// Samples in each packet (1024 for AAC, 960 for Opus).
    pub packet_samples: u32,
    /// Samples the decoder gives out before the sound begins; the file
    /// tells players to drop them.
    pub lead_in: u32,
    pub bitrate: u32,
    pub packets: Vec<Vec<u8>>,
}

fn boxed(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend_from_slice(&((8 + payload.len()) as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(payload);
    out
}

/// A box that starts with a version and flags.
fn full(kind: &[u8; 4], version: u8, flags: u32, payload: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(4 + payload.len());
    body.push(version);
    body.extend_from_slice(&flags.to_be_bytes()[1..]);
    body.extend_from_slice(payload);
    boxed(kind, &body)
}

/// Bytes put together from numbers of different widths.
#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u16(mut self, v: u16) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    fn zeros(mut self, count: usize) -> Self {
        self.0.resize(self.0.len() + count, 0);
        self
    }
    fn raw(mut self, bytes: &[u8]) -> Self {
        self.0.extend_from_slice(bytes);
        self
    }
}

/// The identity transform every track and the film itself carry.
const MATRIX: [u32; 9] = [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000];

fn matrix(mut b: Bytes) -> Bytes {
    for v in MATRIX {
        b = b.u32(v);
    }
    b
}

/// The film's own clock: milliseconds.
const MOVIE_SCALE: u32 = 1000;

/// One track's samples as the index needs them.
struct Track<'a> {
    id: u32,
    /// Ticks a second of this track's clock.
    scale: u32,
    /// Ticks each sample lasts.
    delta: u32,
    sizes: &'a [u32],
    /// 1-based numbers of the samples a player can start from; empty when
    /// every sample is one.
    keys: Vec<u32>,
    /// (first chunk, samples in each chunk from there on), 1-based.
    runs: Vec<(u32, u32)>,
    offsets: Vec<u64>,
    /// Ticks to drop at the start, and the film's length in movie ticks.
    lead_in: u32,
    movie_ticks: u32,
    header: Vec<u8>,
    handler: &'a [u8; 4],
    name: &'a str,
    entry: Vec<u8>,
    size: (u32, u32),
}

impl Track<'_> {
    fn trak(&self, wide: bool) -> Vec<u8> {
        let ticks = self.sizes.len() as u32 * self.delta;
        let tkhd = full(
            b"tkhd",
            0,
            3,
            &matrix(Bytes::default().u32(0).u32(0).u32(self.id).u32(0).u32(self.movie_ticks).zeros(8).u16(0).u16(0).u16(if self.handler == b"soun" { 0x0100 } else { 0 }).u16(0))
                .u32(self.size.0 << 16)
                .u32(self.size.1 << 16)
                .0,
        );
        let elst = full(b"elst", 0, 0, &Bytes::default().u32(1).u32(self.movie_ticks).u32(self.lead_in).u16(1).u16(0).0);
        let mdhd = full(b"mdhd", 0, 0, &Bytes::default().u32(0).u32(0).u32(self.scale).u32(ticks).u16(0x55c4).u16(0).0);
        let hdlr = full(b"hdlr", 0, 0, &Bytes::default().u32(0).raw(self.handler).zeros(12).raw(self.name.as_bytes()).u8(0).0);
        let dinf = boxed(b"dinf", &full(b"dref", 0, 0, &Bytes::default().u32(1).raw(&full(b"url ", 0, 1, &[])).0));
        let stsd = full(b"stsd", 0, 0, &Bytes::default().u32(1).raw(&self.entry).0);
        let stts = full(b"stts", 0, 0, &Bytes::default().u32(1).u32(self.sizes.len() as u32).u32(self.delta).0);
        let mut stsc = Bytes::default().u32(self.runs.len() as u32);
        for (first, count) in &self.runs {
            stsc = stsc.u32(*first).u32(*count).u32(1);
        }
        let mut stsz = Bytes::default().u32(0).u32(self.sizes.len() as u32);
        for size in self.sizes {
            stsz = stsz.u32(*size);
        }
        let mut places = Bytes::default().u32(self.offsets.len() as u32);
        for offset in &self.offsets {
            places = if wide { places.raw(&offset.to_be_bytes()) } else { places.u32(*offset as u32) };
        }
        let mut stbl = [stsd, stts].concat();
        if !self.keys.is_empty() {
            let mut stss = Bytes::default().u32(self.keys.len() as u32);
            for key in &self.keys {
                stss = stss.u32(*key);
            }
            stbl.extend(full(b"stss", 0, 0, &stss.0));
        }
        stbl.extend(full(b"stsc", 0, 0, &stsc.0));
        stbl.extend(full(b"stsz", 0, 0, &stsz.0));
        stbl.extend(full(if wide { b"co64" } else { b"stco" }, 0, 0, &places.0));
        let minf = boxed(b"minf", &[self.header.clone(), dinf, boxed(b"stbl", &stbl)].concat());
        let mdia = boxed(b"mdia", &[mdhd, hdlr, minf].concat());
        boxed(b"trak", &[tkhd, boxed(b"edts", &elst), mdia].concat())
    }
}

/// A length the way MPEG-4 descriptors write it.
fn descriptor(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = payload.len();
    for shift in [21, 14, 7] {
        if len >> shift > 0 {
            out.push(0x80 | ((len >> shift) & 0x7f) as u8);
        }
    }
    out.push((len & 0x7f) as u8);
    out.extend_from_slice(payload);
    out
}

fn video_entry(video: &Video) -> Vec<u8> {
    let (kind, config): (&[u8; 4], Vec<u8>) = match &video.codec {
        VideoCodec::Avc(record) => (b"avc1", boxed(b"avcC", record)),
        // profile 0, level 4.1, 8 bits, 4:2:0, studio range, colours unspecified
        VideoCodec::Vp9 => (b"vp09", full(b"vpcC", 1, 0, &Bytes::default().u8(0).u8(41).u8(0x82).u8(2).u8(2).u8(2).u16(0).0)),
    };
    let entry = Bytes::default().zeros(6).u16(1).zeros(16).u16(video.width as u16).u16(video.height as u16).u32(0x0048_0000).u32(0x0048_0000).u32(0).u16(1).zeros(32).u16(0x0018).u16(0xffff).raw(&config);
    boxed(kind, &entry.0)
}

fn audio_entry(audio: &Audio) -> Vec<u8> {
    let (kind, config): (&[u8; 4], Vec<u8>) = match &audio.codec {
        AudioCodec::Aac(asc) => {
            let decoder = Bytes::default().u8(0x40).u8(0x15).zeros(3).u32(audio.bitrate).u32(audio.bitrate).raw(&descriptor(0x05, asc));
            let es = Bytes::default().u16(0).u8(0).raw(&descriptor(0x04, &decoder.0)).raw(&descriptor(0x06, &[2]));
            (b"mp4a", full(b"esds", 0, 0, &descriptor(0x03, &es.0)))
        }
        AudioCodec::Opus => (b"Opus", boxed(b"dOps", &Bytes::default().u8(0).u8(audio.channels as u8).u16(audio.lead_in as u16).u32(audio.rate).u16(0).u8(0).0)),
    };
    let entry = Bytes::default().zeros(6).u16(1).zeros(8).u16(audio.channels).u16(16).u32(0).u32(audio.rate << 16).raw(&config);
    boxed(kind, &entry.0)
}

/// Collects a film's encoded frames, then writes the file.
pub struct Writer {
    spool: BufWriter<File>,
    spool_path: PathBuf,
    sizes: Vec<u32>,
    keys: Vec<u32>,
}

impl Writer {
    /// `dir` holds the picture until the file is written.
    pub fn new(dir: &Path) -> Result<Writer, String> {
        let spool_path = dir.join("picture.bin");
        let file = File::create(&spool_path).map_err(|e| format!("cannot write {}: {e}", spool_path.display()))?;
        Ok(Writer { spool: BufWriter::with_capacity(1 << 20, file), spool_path, sizes: Vec::new(), keys: Vec::new() })
    }

    /// The next frame, in the order they are shown.
    pub fn frame(&mut self, bytes: &[u8], key: bool) -> Result<(), String> {
        self.spool.write_all(bytes).map_err(|e| format!("cannot write the picture: {e}"))?;
        self.sizes.push(bytes.len() as u32);
        if key {
            self.keys.push(self.sizes.len() as u32);
        }
        Ok(())
    }

    pub fn frames(&self) -> u64 {
        self.sizes.len() as u64
    }

    /// Writes the film to `out`: the frames given so far as `video`, with
    /// `audio` cut to the picture's length.
    pub fn finish(mut self, out: &Path, video: &Video, audio: Option<&Audio>) -> Result<(), String> {
        self.spool.flush().map_err(|e| format!("cannot write the picture: {e}"))?;
        if self.sizes.is_empty() {
            return Err("no frames to write".into());
        }
        if self.keys.first() != Some(&1) {
            return Err("the picture does not start with a frame a player can start from".into());
        }
        let frames = self.sizes.len();
        let seconds = frames as f64 / video.fps;
        let movie_ticks = (seconds * MOVIE_SCALE as f64).round() as u32;
        // The picture's clock ticks 1000 times a frame at a whole fps; other
        // rates (29.97) get the nearest whole number of ticks a second.
        let video_scale = (video.fps * 1000.0).round() as u32;
        // Only the packets that sound while there is picture.
        let packets: &[Vec<u8>] = audio.map_or(&[], |a| {
            let needed = ((seconds * a.rate as f64 + a.lead_in as f64) / a.packet_samples as f64).ceil() as usize;
            &a.packets[..needed.min(a.packets.len())]
        });
        let audio_sizes: Vec<u32> = packets.iter().map(|p| p.len() as u32).collect();
        // A second of picture, then the sound that goes with it.
        let per_chunk = (video.fps.round() as usize).max(1);
        let mut plan: Vec<(bool, usize, usize)> = Vec::new();
        let (mut v, mut a, mut second) = (0usize, 0usize, 1usize);
        while v < frames || a < packets.len() {
            let v_end = (v + per_chunk).min(frames);
            if v_end > v {
                plan.push((true, v, v_end));
                v = v_end;
            }
            if let Some(track) = audio {
                let until = if v >= frames { packets.len() } else { ((second as f64 * track.rate as f64) / track.packet_samples as f64).ceil() as usize };
                let a_end = until.clamp(a, packets.len());
                if a_end > a {
                    plan.push((false, a, a_end));
                    a = a_end;
                }
            }
            second += 1;
        }
        let data: u64 = self.sizes.iter().chain(&audio_sizes).map(|s| *s as u64).sum();
        let ftyp = boxed(b"ftyp", &Bytes::default().raw(b"isom").u32(512).raw(b"isomiso2mp41").raw(if matches!(video.codec, VideoCodec::Avc(_)) { b"avc1" } else { b"vp09" }).0);
        let build = |wide: bool, base: u64| -> Vec<u8> {
            let (mut v_offsets, mut a_offsets, mut v_counts, mut a_counts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            let mut at = base;
            for (is_video, from, to) in &plan {
                let (sizes, offsets, counts) = if *is_video { (&self.sizes, &mut v_offsets, &mut v_counts) } else { (&audio_sizes, &mut a_offsets, &mut a_counts) };
                offsets.push(at);
                counts.push((to - from) as u32);
                at += sizes[*from..*to].iter().map(|s| *s as u64).sum::<u64>();
            }
            let runs = |counts: &[u32]| -> Vec<(u32, u32)> {
                let mut runs: Vec<(u32, u32)> = Vec::new();
                for (i, count) in counts.iter().enumerate() {
                    if runs.last().map(|r| r.1) != Some(*count) {
                        runs.push((i as u32 + 1, *count));
                    }
                }
                runs
            };
            let picture = Track {
                id: 1,
                scale: video_scale,
                delta: 1000,
                sizes: &self.sizes,
                keys: if self.keys.len() == frames { Vec::new() } else { self.keys.clone() },
                runs: runs(&v_counts),
                offsets: v_offsets,
                lead_in: 0,
                movie_ticks,
                header: full(b"vmhd", 0, 1, &[0; 8]),
                handler: b"vide",
                name: "VideoHandler",
                entry: video_entry(video),
                size: (video.width, video.height),
            };
            let mut tracks = picture.trak(wide);
            if let Some(track) = audio {
                let sound = Track {
                    id: 2,
                    scale: track.rate,
                    delta: track.packet_samples,
                    sizes: &audio_sizes,
                    keys: Vec::new(),
                    runs: runs(&a_counts),
                    offsets: a_offsets,
                    lead_in: track.lead_in,
                    movie_ticks,
                    header: full(b"smhd", 0, 0, &[0; 4]),
                    handler: b"soun",
                    name: "SoundHandler",
                    entry: audio_entry(track),
                    size: (0, 0),
                };
                tracks.extend(sound.trak(wide));
            }
            let mvhd = full(b"mvhd", 0, 0, &matrix(Bytes::default().u32(0).u32(0).u32(MOVIE_SCALE).u32(movie_ticks).u32(0x0001_0000).u16(0x0100).zeros(10)).zeros(24).u32(if audio.is_some() { 3 } else { 2 }).0);
            boxed(b"moov", &[mvhd, tracks].concat())
        };
        // The index says where the data is, and the data comes after the
        // index: its size is found first, with places that are not right yet.
        let wide = data + (16 << 20) > u32::MAX as u64;
        let index_size = build(wide, 0).len() as u64;
        let mdat_head: Vec<u8> = if wide { Bytes::default().u32(1).raw(b"mdat").raw(&(16 + data).to_be_bytes()).0 } else { Bytes::default().u32(8 + data as u32).raw(b"mdat").0 };
        let moov = build(wide, ftyp.len() as u64 + index_size + mdat_head.len() as u64);
        let mut file = BufWriter::with_capacity(1 << 20, File::create(out).map_err(|e| format!("cannot write {}: {e}", out.display()))?);
        let mut spool = File::open(&self.spool_path).map_err(|e| format!("cannot read the picture back: {e}"))?;
        let written = (|| -> std::io::Result<()> {
            file.write_all(&ftyp)?;
            file.write_all(&moov)?;
            file.write_all(&mdat_head)?;
            let mut buffer = Vec::new();
            spool.seek(SeekFrom::Start(0))?;
            for (is_video, from, to) in &plan {
                if *is_video {
                    buffer.resize(self.sizes[*from..*to].iter().map(|s| *s as usize).sum(), 0);
                    spool.read_exact(&mut buffer)?;
                    file.write_all(&buffer)?;
                } else {
                    for packet in &packets[*from..*to] {
                        file.write_all(packet)?;
                    }
                }
            }
            file.flush()
        })();
        drop(spool);
        let _ = std::fs::remove_file(&self.spool_path);
        written.map_err(|e| format!("cannot write {}: {e}", out.display()))
    }
}

/// Writes sound alone to `out` (an M4A): `seconds` of `audio`.
pub fn write_sound(out: &Path, audio: &Audio, seconds: f64) -> Result<(), String> {
    let needed = ((seconds * audio.rate as f64 + audio.lead_in as f64) / audio.packet_samples as f64).ceil() as usize;
    let packets = &audio.packets[..needed.min(audio.packets.len())];
    let sizes: Vec<u32> = packets.iter().map(|p| p.len() as u32).collect();
    let movie_ticks = (seconds * MOVIE_SCALE as f64).round() as u32;
    let ftyp = boxed(b"ftyp", &Bytes::default().raw(b"M4A ").u32(512).raw(b"M4A isomiso2").0);
    let build = |base: u64| -> Vec<u8> {
        let sound = Track {
            id: 1,
            scale: audio.rate,
            delta: audio.packet_samples,
            sizes: &sizes,
            keys: Vec::new(),
            runs: vec![(1, sizes.len() as u32)],
            offsets: vec![base],
            lead_in: audio.lead_in,
            movie_ticks,
            header: full(b"smhd", 0, 0, &[0; 4]),
            handler: b"soun",
            name: "SoundHandler",
            entry: audio_entry(audio),
            size: (0, 0),
        };
        let mvhd = full(b"mvhd", 0, 0, &matrix(Bytes::default().u32(0).u32(0).u32(MOVIE_SCALE).u32(movie_ticks).u32(0x0001_0000).u16(0x0100).zeros(10)).zeros(24).u32(2).0);
        boxed(b"moov", &[mvhd, sound.trak(false)].concat())
    };
    let data: usize = packets.iter().map(Vec::len).sum();
    let moov = build(ftyp.len() as u64 + build(0).len() as u64 + 8);
    let mut file = [ftyp, moov, Bytes::default().u32(8 + data as u32).raw(b"mdat").0].concat();
    for packet in packets {
        file.extend_from_slice(packet);
    }
    std::fs::write(out, file).map_err(|e| format!("cannot write {}: {e}", out.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The payload of the first box of `kind` found by walking `path` down from `bytes`.
    fn find<'a>(bytes: &'a [u8], path: &[&[u8; 4]]) -> &'a [u8] {
        let mut at = 0;
        while at + 8 <= bytes.len() {
            let size = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            let kind = &bytes[at + 4..at + 8];
            if kind == path[0] {
                let body = &bytes[at + 8..at + size];
                return if path.len() == 1 { body } else { find(body, &path[1..]) };
            }
            at += size;
        }
        panic!("no {} box", String::from_utf8_lossy(path[0]));
    }

    fn u32s(bytes: &[u8]) -> Vec<u32> {
        bytes.chunks_exact(4).map(|c| u32::from_be_bytes(c.try_into().unwrap())).collect()
    }

    #[test]
    fn every_sample_is_where_the_index_says() {
        let dir = crate::chrome::temp_dir("sw-mux-").unwrap();
        let mut writer = Writer::new(&dir).unwrap();
        // 75 frames at 30 fps (2.5 s); frame i is i + 1 bytes of the value i.
        for i in 0..75usize {
            writer.frame(&vec![i as u8; i + 1], i % 30 == 0).unwrap();
        }
        // AAC-like sound: 1024-sample packets at 48 kHz, 5 s of them (more
        // than the picture), 2112 samples of lead-in.
        let packets: Vec<Vec<u8>> = (0..235usize).map(|i| vec![200 + (i % 50) as u8; 7 + i % 3]).collect();
        let audio = Audio { codec: AudioCodec::Aac(vec![0x11, 0x90]), rate: 48_000, channels: 2, packet_samples: 1024, lead_in: 2112, bitrate: 192_000, packets: packets.clone() };
        let video = Video { codec: VideoCodec::Avc(vec![1, 0x64, 0, 0x33]), width: 1080, height: 1920, fps: 30.0 };
        let out = dir.join("film.mp4");
        writer.finish(&out, &video, Some(&audio)).unwrap();
        let file = std::fs::read(&out).unwrap();
        assert_eq!(&file[4..8], b"ftyp");
        let moov_at = u32::from_be_bytes(file[0..4].try_into().unwrap()) as usize;
        assert_eq!(&file[moov_at + 4..moov_at + 8], b"moov", "the index comes before the data");
        let moov = find(&file, &[b"moov"]);
        assert_eq!(u32s(&find(moov, &[b"mvhd"])[4..])[3], 2500, "2.5 s in milliseconds");
        // Walk both tracks' tables and read every sample back.
        let mut at = 0;
        let mut traks = Vec::new();
        while at + 8 <= moov.len() {
            let size = u32::from_be_bytes(moov[at..at + 4].try_into().unwrap()) as usize;
            if &moov[at + 4..at + 8] == b"trak" {
                traks.push(&moov[at + 8..at + size]);
            }
            at += size;
        }
        assert_eq!(traks.len(), 2);
        let samples_of = |trak: &[u8]| -> Vec<Vec<u8>> {
            let stbl = find(trak, &[b"mdia", b"minf", b"stbl"]);
            let sizes = u32s(&find(stbl, &[b"stsz"])[12..]);
            let offsets = u32s(&find(stbl, &[b"stco"])[8..]);
            let runs = u32s(&find(stbl, &[b"stsc"])[8..]);
            let mut out = Vec::new();
            for (chunk, offset) in offsets.iter().enumerate() {
                let count = runs.chunks_exact(3).filter(|r| r[0] as usize <= chunk + 1).last().unwrap()[1];
                let mut place = *offset as usize;
                for _ in 0..count {
                    let size = sizes[out.len()] as usize;
                    out.push(file[place..place + size].to_vec());
                    place += size;
                }
            }
            assert_eq!(out.len(), sizes.len());
            out
        };
        let frames = samples_of(traks[0]);
        assert_eq!(frames.len(), 75);
        assert!(frames.iter().enumerate().all(|(i, f)| f == &vec![i as u8; i + 1]));
        let keys = u32s(&find(traks[0], &[b"mdia", b"minf", b"stbl", b"stss"])[8..]);
        assert_eq!(keys, vec![1, 31, 61]);
        // The sound is cut to the picture: 2.5 s and the lead-in, in whole packets.
        let sound = samples_of(traks[1]);
        assert_eq!(sound.len(), 120, "ceil((2.5 * 48000 + 2112) / 1024)");
        assert!(sound.iter().zip(&packets).all(|(a, b)| a == b));
        let edit = u32s(&find(traks[1], &[b"edts", b"elst"])[4..]);
        assert_eq!((edit[1], edit[2]), (2500, 2112), "players drop the lead-in");
        let entry = find(traks[1], &[b"mdia", b"minf", b"stbl", b"stsd"]);
        assert_eq!(&entry[12..16], b"mp4a");
        assert!(entry.windows(4).any(|w| w == [0x05, 0x02, 0x11, 0x90]), "the decoder's configuration is in the esds");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_silent_film_has_one_track_and_must_start_on_a_key_frame() {
        let dir = crate::chrome::temp_dir("sw-mux-").unwrap();
        let video = Video { codec: VideoCodec::Vp9, width: 1920, height: 1080, fps: 25.0 };
        let mut writer = Writer::new(&dir).unwrap();
        writer.frame(&[1, 2, 3], false).unwrap();
        assert!(writer.finish(&dir.join("bad.mp4"), &video, None).is_err());
        let mut writer = Writer::new(&dir).unwrap();
        for _ in 0..25 {
            writer.frame(&[9; 10], true).unwrap();
        }
        let out = dir.join("ok.mp4");
        writer.finish(&out, &video, None).unwrap();
        let file = std::fs::read(&out).unwrap();
        let moov = find(&file, &[b"moov"]);
        let stbl = find(moov, &[b"trak", b"mdia", b"minf", b"stbl"]);
        assert_eq!(&find(stbl, &[b"stsd"])[12..16], b"vp09");
        assert_eq!(u32s(&find(moov, &[b"trak", b"mdia", b"mdhd"])[4..])[2], 25_000);
        assert!(!moov.windows(4).any(|w| w == b"soun"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
