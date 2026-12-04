//! Video (O3DE's VideoPlaybackFramework): H.264 films played frame by frame at their own speed (a raw .h264 stream
//! or the video track of an .mp4), the picture handed over as RGBA for a texture; and pictures made into a film
//! (`Recorder`: a cinematic rendered to a movie, a test film).

use std::io::{BufReader, Cursor};
use std::path::Path;

use openh264::decoder::Decoder;
use openh264::encoder::Encoder;
use openh264::formats::{RgbaSliceU8, YUVBuffer, YUVSource};

/// Where the coded frames come from.
enum Source {
    /// NAL units of a raw stream, in order.
    Raw(Vec<Vec<u8>>),
    /// An .mp4's video samples, each one picture (made into start-code form), and its headers.
    Mp4 { samples: Vec<Vec<u8>>, headers: Vec<u8> },
}

pub struct Video {
    source: Source,
    decoder: Decoder,
    /// Where it is in the source (NAL unit or sample).
    next: usize,
    sent_headers: bool,
    pub width: usize,
    pub height: usize,
    /// Pictures a second.
    pub fps: f64,
    /// Seconds played.
    pub time: f64,
    /// Pictures shown so far.
    pub frames: u64,
    pub looping: bool,
    rgba: Vec<u8>,
    finished: bool,
}

fn decoder() -> Result<Decoder, String> {
    Decoder::new().map_err(|e| format!("the video decoder wouldn't start: {e}"))
}

/// AVCC (length before each unit) to start codes, as the decoder reads.
fn annex_b(sample: &[u8], out: &mut Vec<u8>) {
    let mut at = 0;
    while at + 4 <= sample.len() {
        let len = u32::from_be_bytes([sample[at], sample[at + 1], sample[at + 2], sample[at + 3]]) as usize;
        at += 4;
        let end = (at + len).min(sample.len());
        out.extend_from_slice(&[0, 0, 0, 1]);
        out.extend_from_slice(&sample[at..end]);
        at = end;
    }
}

impl Video {
    /// Opens a film: `.h264` / `.264` (a raw stream, played at `fps_if_raw`) or `.mp4`.
    pub fn open(path: &Path, fps_if_raw: f64) -> Result<Video, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
        let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "mp4" | "m4v" | "mov" => Video::from_mp4(bytes),
            "h264" | "264" => Video::from_h264(&bytes, fps_if_raw),
            other => Err(format!("a .{other} film isn't one Hearth plays (H.264 in .mp4, or .h264)")),
        }
    }

    /// A raw H.264 stream (start codes).
    pub fn from_h264(stream: &[u8], fps: f64) -> Result<Video, String> {
        let units: Vec<Vec<u8>> = openh264::nal_units(stream).map(|u| u.to_vec()).collect();
        if units.is_empty() {
            return Err("there's no H.264 in it".into());
        }
        Video::start(Source::Raw(units), fps.clamp(1.0, 240.0))
    }

    /// An .mp4's first video track.
    pub fn from_mp4(bytes: Vec<u8>) -> Result<Video, String> {
        let size = bytes.len() as u64;
        let mut reader = mp4::Mp4Reader::read_header(BufReader::new(Cursor::new(bytes)), size).map_err(|e| format!("not an .mp4 it can read: {e}"))?;
        let track = reader
            .tracks()
            .values()
            .filter(|t| matches!(t.media_type(), Ok(mp4::MediaType::H264)))
            .map(|t| (t.track_id(), t.frame_rate(), t.sequence_parameter_set().map(|s| s.to_vec()), t.picture_parameter_set().map(|p| p.to_vec())))
            .min_by_key(|t| t.0);
        let Some((id, fps, Ok(sps), Ok(pps))) = track else { return Err("the .mp4 has no H.264 video (other kinds aren't played yet)".into()) };
        let mut headers = Vec::new();
        for unit in [sps, pps] {
            headers.extend_from_slice(&[0, 0, 0, 1]);
            headers.extend_from_slice(&unit);
        }
        let count = reader.sample_count(id).map_err(|e| e.to_string())?;
        let mut samples = Vec::with_capacity(count as usize);
        for k in 1..=count {
            if let Ok(Some(s)) = reader.read_sample(id, k) {
                let mut frame = Vec::with_capacity(s.bytes.len() + 16);
                annex_b(&s.bytes, &mut frame);
                samples.push(frame);
            }
        }
        if samples.is_empty() {
            return Err("the .mp4's video has no pictures".into());
        }
        Video::start(Source::Mp4 { samples, headers }, if fps.is_finite() && fps > 0.0 { fps } else { 30.0 })
    }

    fn start(source: Source, fps: f64) -> Result<Video, String> {
        let mut v = Video { source, decoder: decoder()?, next: 0, sent_headers: false, width: 0, height: 0, fps, time: 0.0, frames: 0, looping: false, rgba: Vec::new(), finished: false };
        // The first picture, so its size is known straight away.
        if !v.decode_next()? {
            return Err("the film has no pictures it can decode".into());
        }
        Ok(v)
    }

    /// Decodes until the next picture; false at the end.
    fn decode_next(&mut self) -> Result<bool, String> {
        loop {
            let packet: Vec<u8> = match &self.source {
                Source::Raw(units) => match units.get(self.next) {
                    Some(u) => u.clone(),
                    None => return Ok(false),
                },
                Source::Mp4 { samples, headers } => match samples.get(self.next) {
                    Some(s) if !self.sent_headers => {
                        self.sent_headers = true;
                        let mut p = headers.clone();
                        p.extend_from_slice(s);
                        p
                    }
                    Some(s) => s.clone(),
                    None => return Ok(false),
                },
            };
            self.next += 1;
            let picture = self.decoder.decode(&packet).map_err(|e| format!("the film is damaged here: {e}"))?;
            if let Some(yuv) = picture {
                let (w, h) = yuv.dimensions();
                if (w, h) != (self.width, self.height) {
                    self.width = w;
                    self.height = h;
                    self.rgba = vec![0; w * h * 4];
                }
                yuv.write_rgba8(&mut self.rgba);
                self.frames += 1;
                return Ok(true);
            }
        }
    }

    /// Plays on by `dt` seconds; true when the picture changed.
    pub fn advance(&mut self, dt: f64) -> Result<bool, String> {
        if self.finished {
            return Ok(false);
        }
        self.time += dt.max(0.0);
        let mut changed = false;
        // The picture for now (catching up whole frames if the game was slow, at most two seconds' worth; further
        // behind than that, the film carries on from where it is rather than racing).
        let mut budget = (self.fps * 2.0).ceil() as u32;
        let mut restarts = 0;
        while (self.frames as f64) <= self.time * self.fps {
            if budget == 0 {
                self.time = self.frames as f64 / self.fps;
                break;
            }
            if self.decode_next()? {
                budget -= 1;
                changed = true;
            } else if self.looping && restarts < 2 {
                // Starting again doesn't use up the catching up (twice at most: a film with no pictures left).
                restarts += 1;
                self.next = 0;
                self.sent_headers = false;
                self.decoder = decoder()?;
                self.time -= self.frames as f64 / self.fps;
                self.frames = 0;
            } else {
                self.finished = true;
                break;
            }
        }
        Ok(changed)
    }

    /// The picture now: RGBA, 8 bits a channel, top row first, `width` by `height`.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    pub fn finished(&self) -> bool {
        self.finished
    }

    /// The film's length in seconds, when it's known (an .mp4's or a raw stream's picture count).
    pub fn seconds(&self) -> Option<f64> {
        match &self.source {
            Source::Mp4 { samples, .. } => Some(samples.len() as f64 / self.fps),
            Source::Raw(_) => None,
        }
    }
}

/// Makes pictures into an H.264 film (a raw stream any player opens with its frame rate given, or wrap it).
pub struct Recorder {
    encoder: Encoder,
    width: usize,
    height: usize,
    pub stream: Vec<u8>,
    pub frames: u64,
}

impl Recorder {
    pub fn new(width: usize, height: usize) -> Result<Recorder, String> {
        if width < 16 || height < 16 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(format!("a film's size must be even and at least 16 (not {width} x {height})"));
        }
        let encoder = Encoder::new().map_err(|e| format!("the video encoder wouldn't start: {e}"))?;
        Ok(Recorder { encoder, width, height, stream: Vec::new(), frames: 0 })
    }

    /// Adds a picture (RGBA, top row first, the recorder's size).
    pub fn add(&mut self, rgba: &[u8]) -> Result<(), String> {
        if rgba.len() != self.width * self.height * 4 {
            return Err(format!("the picture isn't {} x {}", self.width, self.height));
        }
        let yuv = YUVBuffer::from_rgb8_source(RgbaSliceU8::new(rgba, (self.width, self.height)));
        let bits = self.encoder.encode(&yuv).map_err(|e| format!("couldn't make the film: {e}"))?;
        bits.write_vec(&mut self.stream);
        self.frames += 1;
        Ok(())
    }

    /// Writes the film (written whole or not at all).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let tmp = path.with_extension("h264.part");
        std::fs::write(&tmp, &self.stream).map_err(|e| format!("can't write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, path).map_err(|e| format!("can't save {}: {e}", path.display()))
    }
}
