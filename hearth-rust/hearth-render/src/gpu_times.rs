//! The graphics card's own timings (the Profiler's graphics part): a timestamp between each part of the frame
//! (shadows, depth, the solid things, decals and reflections, particles and lines, the finishing pass), read back a
//! frame or two later without ever waiting for the card. Only on cards that can stamp inside a frame (wgpu's
//! TIMESTAMP_QUERY_INSIDE_ENCODERS); elsewhere there are simply no timings.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

/// Marks a frame can have.
const MOST: u32 = 16;

pub struct GpuTimes {
    set: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    /// Nanoseconds a tick.
    period: f32,
    /// This frame's marks, in order (each names the part that ends there).
    marks: Vec<&'static str>,
    timing: bool,
    /// Marks sent and being read back: 0 waiting, 1 there, 2 failed.
    waiting: Option<(Vec<&'static str>, Arc<AtomicU8>)>,
    /// The last frame read back: each part and its milliseconds on the card.
    pub last: Vec<(&'static str, f32)>,
}

impl GpuTimes {
    /// The features a device needs for this.
    pub const FEATURES: wgpu::Features = wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> GpuTimes {
        let set = device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("hearth gpu times"), ty: wgpu::QueryType::Timestamp, count: MOST });
        let size = MOST as u64 * 8;
        let resolve = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu times resolve"), size, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gpu times read"), size, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        GpuTimes { set, resolve, read, period: queue.get_timestamp_period(), marks: Vec::new(), timing: false, waiting: None, last: Vec::new() }
    }

    /// Starts a frame: picks up the last numbers if they've come back. A frame isn't timed while the one before is
    /// still being read.
    pub fn begin(&mut self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder) {
        self.marks.clear();
        self.timing = false;
        if let Some((marks, state)) = &self.waiting {
            let _ = device.poll(wgpu::PollType::Poll);
            match state.load(Ordering::Acquire) {
                0 => return,
                1 => {
                    let n = marks.len() as u64 * 8;
                    let ticks: Vec<u64> = match self.read.slice(..n).get_mapped_range() {
                        Ok(view) => view.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap_or([0; 8]))).collect(),
                        Err(_) => Vec::new(),
                    };
                    self.read.unmap();
                    self.last = parts(marks, &ticks, self.period);
                }
                _ => {}
            }
            self.waiting = None;
        }
        self.timing = true;
        self.mark(encoder, "start");
    }

    /// A timestamp here: the part of the frame since the last one is called `name`.
    pub fn mark(&mut self, encoder: &mut wgpu::CommandEncoder, name: &'static str) {
        if self.timing && (self.marks.len() as u32) < MOST {
            encoder.write_timestamp(&self.set, self.marks.len() as u32);
            self.marks.push(name);
        }
    }

    /// Ends the frame's timings (before the frame is sent).
    pub fn end(&mut self, encoder: &mut wgpu::CommandEncoder) {
        let n = self.marks.len() as u32;
        if !self.timing || n < 2 {
            return;
        }
        encoder.resolve_query_set(&self.set, 0..n, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.read, 0, n as u64 * 8);
    }

    /// After the frame is sent: asks for its numbers back (they're picked up by a later `begin`).
    pub fn sent(&mut self) {
        if !self.timing || self.marks.len() < 2 || self.waiting.is_some() {
            return;
        }
        let state = Arc::new(AtomicU8::new(0));
        let s = state.clone();
        self.read.slice(..self.marks.len() as u64 * 8).map_async(wgpu::MapMode::Read, move |r| s.store(if r.is_ok() { 1 } else { 2 }, Ordering::Release));
        self.waiting = Some((std::mem::take(&mut self.marks), state));
        self.timing = false;
    }
}

/// Each part's milliseconds from the ticks at each mark (a part that seems to go backwards counts as 0).
pub fn parts(marks: &[&'static str], ticks: &[u64], period: f32) -> Vec<(&'static str, f32)> {
    ticks.windows(2).zip(marks.iter().skip(1)).map(|(w, name)| (*name, w[1].saturating_sub(w[0]) as f32 * period / 1e6)).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn parts_are_the_time_between_marks() {
        let p = super::parts(&["start", "shadows", "solid things"], &[1000, 3_001_000, 3_501_000], 1.0);
        assert_eq!(p, vec![("shadows", 3.0), ("solid things", 0.5)]);
        assert_eq!(super::parts(&["start", "x"], &[10, 5], 1.0), vec![("x", 0.0)], "never below nothing");
        assert!(super::parts(&["start"], &[1], 1.0).is_empty());
    }
}
