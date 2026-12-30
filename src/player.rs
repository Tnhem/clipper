//! Video preview: ffmpeg decodes frames and sound into pipes, we show and play them.
//!
//! A `Decoder` starts at one frame and only runs forwards, pausing by itself when its
//! small queue is full. Seeking replaces it with a new one.

use crate::media::Media;
use crate::plan::Audio;
use crate::process::{command, Process};
use crate::sound::Sound;
use std::io::Read;
use std::process::Stdio;
use std::sync::mpsc::{sync_channel, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// Preview frames are scaled to fit this box.
const MAX_LONG_SIDE: f64 = 1280.0;
/// Frames shown per second at most while playing. Stepping still sees every frame.
const MAX_PLAY_FPS: f64 = 60.0;
/// How long playback waits for sound before starting without it.
const SOUND_WAIT: Duration = Duration::from_millis(1500);

pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

struct Decoder {
    _process: Process,
    frames: Receiver<Vec<u8>>,
    /// Time of the next frame to come out of `frames`.
    next_time: f64,
    fps: f64,
    ended: bool,
}

impl Decoder {
    fn start(media: &Media, size: (usize, usize), time: f64, fps: f64, wake: Wake) -> Result<Decoder, String> {
        // Aim a quarter frame early, so rounding can't skip the frame we want or
        // include the one before it.
        let seek = (time - 0.25 / media.fps_or_default()).max(0.0);
        let mut cmd = command("ffmpeg");
        cmd.args(["-v", "error", "-ss", &format!("{seek:.6}"), "-i"])
            .arg(&media.path)
            .args(["-map", &format!("0:{}", media.video_stream)])
            .args(["-vf", &format!("fps={fps:.6}:start_time=0,scale={}:{}", size.0, size.1)])
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        let mut process = Process::spawn(&mut cmd).map_err(|e| format!("Couldn't run ffmpeg: {e}"))?;
        let mut stdout = process.take_stdout().unwrap();

        let (tx, frames) = sync_channel(6);
        thread::spawn(move || loop {
            let mut rgba = vec![0; size.0 * size.1 * 4];
            let done = stdout.read_exact(&mut rgba).is_err() || tx.send(rgba).is_err();
            if done {
                drop(tx);
                wake();
                return;
            }
            wake();
        });
        Ok(Decoder { _process: process, frames, next_time: time, fps, ended: false })
    }

    fn next(&mut self) -> Option<(f64, Vec<u8>)> {
        match self.frames.try_recv() {
            Ok(rgba) => {
                let time = self.next_time;
                self.next_time += 1.0 / self.fps;
                Some((time, rgba))
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                self.ended = true;
                None
            }
        }
    }
}

pub type Wake = Box<dyn Fn() + Send>;

enum State {
    Paused,
    /// Waiting for the first frame and some sound, so both start together.
    Starting { since: Instant },
    Playing { since: Instant, from: f64 },
}

pub struct Player {
    media: Media,
    size: (usize, usize),
    make_wake: Box<dyn Fn() -> Wake>,
    decoder: Option<Decoder>,
    sound: Option<Sound>,
    state: State,
    /// Time of the frame on screen.
    position: f64,
    /// Where the user is heading, while its frame is still being decoded.
    seeking: Option<f64>,
    /// A newer target that arrived while `seeking` was busy.
    queued: Option<f64>,
    frame: Option<Frame>,
    /// A frame decoded slightly ahead of time during playback.
    upcoming: Option<(f64, Vec<u8>)>,
    /// Which audio to play. Takes effect the next time playback starts.
    pub audio: Audio,
    pub error: Option<String>,
}

impl Player {
    pub fn new(media: &Media, make_wake: impl Fn() -> Wake + 'static) -> Player {
        let long = f64::from(media.width.max(media.height));
        let scale = (MAX_LONG_SIDE / long).min(1.0);
        let fit = |n: u32| ((f64::from(n) * scale / 2.0).round() as usize * 2).max(2);
        let mut player = Player {
            media: media.clone(),
            size: (fit(media.width), fit(media.height)),
            make_wake: Box::new(make_wake),
            decoder: None,
            sound: None,
            state: State::Paused,
            position: 0.0,
            seeking: None,
            queued: None,
            frame: None,
            upcoming: None,
            audio: Audio::Track(0),
            error: None,
        };
        player.seek(0.0);
        player
    }

    pub fn is_playing(&self) -> bool {
        !matches!(self.state, State::Paused)
    }

    /// The current time: exact, and already updated when a seek is still loading.
    pub fn position(&self) -> f64 {
        self.queued.or(self.seeking).unwrap_or(self.position)
    }

    #[cfg(test)]
    pub fn is_settled(&self) -> bool {
        self.seeking.is_none() && self.queued.is_none()
    }

    /// The newest frame, once.
    pub fn take_frame(&mut self) -> Option<Frame> {
        self.frame.take()
    }

    pub fn toggle(&mut self) {
        if self.is_playing() {
            self.pause();
        } else {
            self.play();
        }
    }

    pub fn play(&mut self) {
        let mut from = self.position();
        if from >= self.last_frame_time() - 1e-6 {
            from = 0.0;
        }
        self.start_playing(from);
    }

    fn start_playing(&mut self, from: f64) {
        self.queued = None;
        self.sound = Sound::start(&self.media, self.audio, from);
        self.state = State::Starting { since: Instant::now() };
        self.decode_from(from, self.media.fps_or_default().min(MAX_PLAY_FPS));
    }

    pub fn pause(&mut self) {
        if !self.is_playing() {
            return;
        }
        let target = self.position();
        self.state = State::Paused;
        self.sound = None;
        // Playback may run at a reduced rate; land on a real source frame.
        self.seek(target);
    }

    /// Jump to the frame nearest to `time`.
    pub fn seek(&mut self, time: f64) {
        let time = self.snap(time);
        if self.is_playing() {
            self.start_playing(time);
        } else if self.seeking.is_some() {
            // Let the current frame arrive first. Otherwise dragging quickly would
            // restart the decoder forever and never show anything.
            self.queued = Some(time);
        } else {
            self.decode_from(time, self.media.fps_or_default());
        }
    }

    /// Move by whole frames.
    pub fn step(&mut self, frames: i32) {
        self.pause();
        let target = self.snap(self.position() + f64::from(frames) / self.media.fps_or_default());
        let ready = self.seeking.is_none()
            && self.decoder.as_ref().is_some_and(|d| !d.ended && (d.next_time - target).abs() < 1e-6);
        if ready {
            // The next frame is already decoded and waiting.
            self.seeking = Some(target);
        } else {
            self.seek(target);
        }
    }

    pub fn snap(&self, time: f64) -> f64 {
        let fps = self.media.fps_or_default();
        let time = time.clamp(0.0, self.last_frame_time());
        (time * fps).round() / fps
    }

    pub fn last_frame_time(&self) -> f64 {
        let fps = self.media.fps_or_default();
        (((self.media.duration * fps) - 0.5).floor().max(0.0)) / fps
    }

    fn decode_from(&mut self, time: f64, fps: f64) {
        self.upcoming = None;
        self.seeking = Some(time);
        // Stop the old one first; two decoders would compete for no reason.
        self.decoder = None;
        match Decoder::start(&self.media, self.size, time, fps, (self.make_wake)()) {
            Ok(decoder) => self.decoder = Some(decoder),
            Err(e) => {
                self.error = Some(e);
                self.seeking = None;
                self.state = State::Paused;
            }
        }
    }

    fn show(&mut self, time: f64, rgba: Vec<u8>) {
        self.position = time;
        self.frame = Some(Frame { width: self.size.0, height: self.size.1, rgba });
    }

    /// Advance. Returns how soon to call this again, if anything is going on.
    pub fn update(&mut self) -> Option<Duration> {
        match self.state {
            State::Paused => self.update_seek(),
            State::Starting { since } => self.update_starting(since),
            State::Playing { since, from } => self.update_playing(since, from),
        }
    }

    fn update_seek(&mut self) -> Option<Duration> {
        let target = self.seeking?;
        let decoder = self.decoder.as_mut()?;
        match decoder.next() {
            Some((time, rgba)) => self.show(time, rgba),
            // No picture there (some files end early): keep the old one on screen.
            None if decoder.ended => self.position = target,
            None => return None, // The decoder thread wakes us.
        }
        self.seeking = None;
        if let Some(next) = self.queued.take() {
            self.seek(next);
        }
        None
    }

    fn update_starting(&mut self, since: Instant) -> Option<Duration> {
        let decoder = self.decoder.as_mut()?;
        if self.seeking.is_some() {
            match decoder.next() {
                Some((time, rgba)) => {
                    self.seeking = None;
                    self.show(time, rgba);
                }
                None if decoder.ended => {
                    self.position = self.seeking.take().unwrap_or(self.position);
                }
                None => return None,
            }
        }
        let sound_ready = self.sound.as_ref().is_none_or(Sound::is_ready);
        if !sound_ready && since.elapsed() < SOUND_WAIT {
            return Some(Duration::from_millis(5));
        }
        if let Some(sound) = &self.sound {
            sound.play();
        }
        self.state = State::Playing { since: Instant::now(), from: self.position };
        Some(Duration::ZERO)
    }

    fn update_playing(&mut self, since: Instant, from: f64) -> Option<Duration> {
        let now = from + since.elapsed().as_secs_f64();
        let mut latest = None;
        // Skip frames that are already late, showing only the newest one due.
        loop {
            if self.upcoming.is_none() {
                self.upcoming = self.decoder.as_mut().and_then(Decoder::next);
            }
            match self.upcoming.take_if(|(time, _)| *time <= now) {
                Some(due) => latest = Some(due),
                None => break,
            }
        }
        if let Some((time, rgba)) = latest {
            self.show(time, rgba);
        }
        match &self.upcoming {
            Some((time, _)) => Some(Duration::from_secs_f64((time - now).max(0.0))),
            None if self.decoder.as_ref().is_none_or(|d| d.ended) => {
                self.state = State::Paused;
                self.sound = None;
                None
            }
            None => Some(Duration::from_millis(5)),
        }
    }
}
