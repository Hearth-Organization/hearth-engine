//! The microphone (O3DE's Microphone gem): what the default input device hears, as mono samples a game can read
//! (voice chat, "the monster heard you", a level meter in Settings), and how loud it is now. A computer with no
//! microphone (or none allowed) gets a plain reason, never a crash.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

/// The most kept waiting to be read (seconds): older sound is dropped.
const KEEP_SECONDS: usize = 10;

#[derive(Default)]
struct Heard {
    samples: VecDeque<f32>,
    level: f32,
    cap: usize,
    problem: Option<String>,
}

pub struct Microphone {
    _stream: cpal::Stream,
    heard: Arc<Mutex<Heard>>,
    /// Samples a second.
    pub rate: u32,
    pub name: String,
}

/// Mixes interleaved channels down to one.
pub fn mixdown(interleaved: &[f32], channels: usize) -> Vec<f32> {
    let channels = channels.max(1);
    interleaved.chunks(channels).map(|f| f.iter().sum::<f32>() / f.len() as f32).collect()
}

/// How loud some sound is (root mean square, 0 to 1).
pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt()
}

fn keep(heard: &Arc<Mutex<Heard>>, mono: Vec<f32>) {
    if let Ok(mut h) = heard.lock() {
        h.level = rms(&mono);
        h.samples.extend(mono);
        let cap = h.cap;
        while h.samples.len() > cap {
            h.samples.pop_front();
        }
    }
}

impl Microphone {
    /// Starts listening on the default microphone.
    pub fn open() -> Result<Microphone, String> {
        let host = cpal::default_host();
        let device = host.default_input_device().ok_or("there's no microphone (none plugged in, or none this program may use)")?;
        let name = device.description().map(|d| d.to_string()).unwrap_or_else(|_| "Microphone".into());
        let supported = device.default_input_config().map_err(|e| format!("the microphone can't be used: {e}"))?;
        let config = supported.config();
        let (rate, channels) = (config.sample_rate, config.channels as usize);
        let heard = Arc::new(Mutex::new(Heard { cap: rate as usize * KEEP_SECONDS, ..Heard::default() }));
        let on_error = {
            let heard = heard.clone();
            move |e: cpal::StreamError| {
                if let Ok(mut h) = heard.lock() {
                    h.problem = Some(format!("the microphone stopped: {e}"));
                }
            }
        };
        let h2 = heard.clone();
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(&config, move |d: &[f32], _: &cpal::InputCallbackInfo| keep(&h2, mixdown(d, channels)), on_error, None),
            cpal::SampleFormat::I16 => device.build_input_stream(&config, move |d: &[i16], _: &cpal::InputCallbackInfo| keep(&h2, mixdown(&d.iter().map(|s| *s as f32 / 32768.0).collect::<Vec<_>>(), channels)), on_error, None),
            cpal::SampleFormat::U16 => device.build_input_stream(&config, move |d: &[u16], _: &cpal::InputCallbackInfo| keep(&h2, mixdown(&d.iter().map(|s| (*s as f32 - 32768.0) / 32768.0).collect::<Vec<_>>(), channels)), on_error, None),
            cpal::SampleFormat::I32 => device.build_input_stream(&config, move |d: &[i32], _: &cpal::InputCallbackInfo| keep(&h2, mixdown(&d.iter().map(|s| *s as f32 / 2147483648.0).collect::<Vec<_>>(), channels)), on_error, None),
            other => return Err(format!("the microphone sends sound as {other}, which Hearth doesn't read yet")),
        }
        .map_err(|e| format!("the microphone can't be used: {e}"))?;
        stream.play().map_err(|e| format!("the microphone wouldn't start: {e}"))?;
        Ok(Microphone { _stream: stream, heard, rate, name })
    }

    /// How loud it is right now (0 to 1).
    pub fn level(&self) -> f32 {
        self.heard.lock().map(|h| h.level).unwrap_or(0.0)
    }

    /// Everything heard since the last call (mono, -1 to 1).
    pub fn take(&self) -> Vec<f32> {
        self.heard.lock().map(|mut h| h.samples.drain(..).collect()).unwrap_or_default()
    }

    /// Why it stopped working, if it did.
    pub fn problem(&self) -> Option<String> {
        self.heard.lock().ok().and_then(|h| h.problem.clone())
    }
}
