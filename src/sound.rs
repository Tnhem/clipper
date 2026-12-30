//! Sound for the preview, decoded by ffmpeg and played on the default output device.

use crate::media::Media;
use crate::plan::Audio;
use crate::process::{command, Process};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::collections::VecDeque;
use std::io::Read;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// Decoded audio waiting to be played, as interleaved stereo.
#[derive(Default)]
struct Buffer {
    samples: Mutex<VecDeque<[f32; 2]>>,
    playing: AtomicBool,
    ended: AtomicBool,
    closed: AtomicBool,
}

pub struct Sound {
    buffer: Arc<Buffer>,
    rate: usize,
    _process: Process,
    _stream: Stream,
}

impl Sound {
    /// Prepare sound from `time` on. `None` if there's no audio track or no speakers:
    /// the preview then simply plays silently.
    pub fn start(media: &Media, audio: Audio, time: f64) -> Option<Sound> {
        if media.audio.is_empty() {
            return None;
        }
        let device = cpal::default_host().default_output_device()?;
        let supported = device.default_output_config().ok()?;
        let format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let rate = config.sample_rate as usize;

        let buffer = Arc::new(Buffer::default());
        let stream = match format {
            SampleFormat::F32 => open::<f32>(&device, config, buffer.clone()),
            SampleFormat::I16 => open::<i16>(&device, config, buffer.clone()),
            SampleFormat::I32 => open::<i32>(&device, config, buffer.clone()),
            SampleFormat::U8 => open::<u8>(&device, config, buffer.clone()),
            _ => None,
        }?;

        let mut cmd = command("ffmpeg");
        cmd.args(["-v", "error", "-ss", &format!("{time:.6}"), "-i"])
            .arg(&media.path)
            .args(["-filter_complex", &filter(media, audio), "-map", "[out]"])
            .args(["-f", "f32le", "-ac", "2", "-ar", &rate.to_string(), "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut process = Process::spawn(&mut cmd).ok()?;
        let mut stdout = process.take_stdout()?;

        let filler = buffer.clone();
        thread::spawn(move || {
            let mut chunk = [0u8; 8 * 1024];
            while !filler.closed.load(Ordering::Relaxed) && stdout.read_exact(&mut chunk).is_ok() {
                let sample = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                let decoded = chunk.chunks_exact(8).map(|c| [sample(c), sample(&c[4..])]);
                filler.samples.lock().unwrap().extend(decoded);
                // Keep about a second ready.
                while filler.samples.lock().unwrap().len() > rate
                    && !filler.closed.load(Ordering::Relaxed)
                {
                    thread::sleep(Duration::from_millis(20));
                }
            }
            filler.ended.store(true, Ordering::Relaxed);
        });

        stream.play().ok()?;
        Some(Sound { buffer, rate, _process: process, _stream: stream })
    }

    /// Enough is decoded to start without a gap.
    pub fn is_ready(&self) -> bool {
        self.buffer.ended.load(Ordering::Relaxed)
            || self.buffer.samples.lock().unwrap().len() > self.rate / 10
    }

    pub fn play(&self) {
        self.buffer.playing.store(true, Ordering::Relaxed);
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.buffer.playing.store(false, Ordering::Relaxed);
        self.buffer.closed.store(true, Ordering::Relaxed);
    }
}

/// Pick what to listen to, matching what will be exported. With audio turned off for
/// the export, the preview still plays the first track.
fn filter(media: &Media, audio: Audio) -> String {
    // Pads the start if a track begins later than the video.
    const ALIGN: &str = "aresample=async=1:first_pts=0";
    match audio {
        Audio::Mix => {
            let inputs: String = (0..media.audio.len()).map(|i| format!("[0:a:{i}]")).collect();
            format!("{inputs}amix=inputs={}:normalize=0,{ALIGN}[out]", media.audio.len())
        }
        Audio::Track(i) if i < media.audio.len() => format!("[0:a:{i}]{ALIGN}[out]"),
        _ => format!("[0:a:0]{ALIGN}[out]"),
    }
}

fn open<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    buffer: Arc<Buffer>,
) -> Option<Stream> {
    let channels = config.channels as usize;
    // Samples owed after running dry. Skipping them later keeps sound and picture together.
    let mut behind = 0usize;
    device
        .build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                let playing = buffer.playing.load(Ordering::Relaxed);
                let mut samples = buffer.samples.lock().unwrap();
                if playing {
                    let skip = behind.min(samples.len());
                    samples.drain(..skip);
                    behind -= skip;
                }
                for frame in out.chunks_mut(channels) {
                    let next = if playing { samples.pop_front() } else { None };
                    if playing && next.is_none() {
                        behind += 1;
                    }
                    let [left, right] = next.unwrap_or([0.0; 2]);
                    for (i, slot) in frame.iter_mut().enumerate() {
                        *slot = T::from_sample(match (channels, i) {
                            (1, _) => (left + right) / 2.0,
                            (_, 0) => left,
                            (_, 1) => right,
                            _ => 0.0,
                        });
                    }
                }
            },
            |_| {},
            None,
        )
        .ok()
}
