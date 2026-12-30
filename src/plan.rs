//! Export settings and the maths that turns them into a resolution and bitrate.

use crate::media::Media;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Lossless,
    Precise,
    Compress,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    H264,
    H265,
    Av1,
}

impl Codec {
    pub const ALL: [Codec; 3] = [Codec::H264, Codec::H265, Codec::Av1];

    pub fn label(self) -> &'static str {
        match self {
            Codec::H264 => "H.264",
            Codec::H265 => "H.265",
            Codec::Av1 => "AV1",
        }
    }

    pub fn encoder(self) -> &'static str {
        match self {
            Codec::H264 => "h264_nvenc",
            Codec::H265 => "hevc_nvenc",
            Codec::Av1 => "av1_nvenc",
        }
    }

    /// Bits per pixel per frame that this codec needs to look good.
    fn good_bpp(self) -> f64 {
        match self {
            Codec::H264 => 0.085,
            Codec::H265 => 0.060,
            Codec::Av1 => 0.045,
        }
    }
}

/// What to do with the source's audio tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Audio {
    Off,
    Track(usize),
    /// All tracks mixed into one.
    Mix,
    /// All tracks kept separate.
    All,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub mode: Mode,
    pub codec: Codec,
    pub target_mb: u32,
    /// Short side in pixels. `None` picks one to suit the bitrate.
    pub resolution: Option<u32>,
    /// `None` keeps the source rate.
    pub fps: Option<u32>,
    pub audio: Audio,
    pub gain_db: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            mode: Mode::Compress,
            codec: Codec::H265,
            target_mb: 25,
            resolution: None,
            fps: None,
            audio: Audio::Track(0),
            gain_db: 0.0,
        }
    }
}

pub const TARGET_SIZES: [u32; 6] = [8, 25, 50, 100, 200, 500];
pub const RESOLUTIONS: [u32; 7] = [2160, 1440, 1080, 720, 540, 480, 360];
pub const FRAME_RATES: [u32; 6] = [24, 30, 60, 90, 120, 240];

const AUTO_LADDER: [u32; 9] = [240, 360, 480, 540, 720, 900, 1080, 1440, 2160];
/// Below this, video is unwatchable and the encoder can't hit the rate anyway.
const MIN_VIDEO_BPS: f64 = 50_000.0;
/// Share of the size budget actually used, so the result lands under the target.
const SAFETY: f64 = 0.95;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Compression {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub video_bps: f64,
    /// Per audio track.
    pub audio_bps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TooLong {
    /// The longest clip, in seconds, that fits the target.
    pub max_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Excellent,
    Good,
    Acceptable,
    Poor,
    VeryPoor,
}

impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Quality::Excellent => "Excellent",
            Quality::Good => "Good",
            Quality::Acceptable => "Acceptable",
            Quality::Poor => "Poor",
            Quality::VeryPoor => "Very poor",
        }
    }
}

/// "MB" means MiB, as in Windows Explorer.
pub fn target_bytes(target_mb: u32) -> u64 {
    u64::from(target_mb) * 1024 * 1024
}

/// Output frame rate: never above the source.
pub fn output_fps(media: &Media, settings: &Settings) -> f64 {
    let source = media.fps_or_default();
    settings.fps.map_or(source, |f| f64::from(f).min(source))
}

pub fn audio_track_count(media: &Media, audio: Audio) -> usize {
    match audio {
        _ if media.audio.is_empty() => 0,
        Audio::Off => 0,
        Audio::Track(_) | Audio::Mix => 1,
        Audio::All => media.audio.len(),
    }
}

/// Work out bitrate and resolution for Compress mode.
pub fn compression(media: &Media, s: &Settings, seconds: f64) -> Result<Compression, TooLong> {
    let fps = output_fps(media, s);
    let tracks = audio_track_count(media, s.audio) as f64;
    let audio_bps = match s.target_mb {
        0..=8 => 64_000.0,
        9..=25 => 96_000.0,
        _ => 128_000.0,
    };
    // The MP4 index costs a few bytes per frame, which adds up at very low bitrates.
    let overhead_bps = fps * 28.0 * 8.0 + tracks * 48.0 * 12.0 * 8.0;
    let fixed_bps = tracks * audio_bps + overhead_bps;
    let budget_bits = target_bytes(s.target_mb) as f64 * 8.0 * SAFETY;

    let video_bps = budget_bits / seconds.max(0.001) - fixed_bps;
    if video_bps < MIN_VIDEO_BPS {
        return Err(TooLong {
            max_seconds: budget_bits / (fixed_bps + MIN_VIDEO_BPS),
        });
    }

    let short = match s.resolution {
        Some(r) => r.min(media.short_side()),
        None => auto_resolution(media, video_bps, fps, s.codec),
    };
    let (width, height) = scaled_size(media, short);
    Ok(Compression { width, height, fps, video_bps, audio_bps })
}

/// The largest resolution the bitrate can feed, up to and including the source's own.
fn auto_resolution(media: &Media, video_bps: f64, fps: f64, codec: Codec) -> u32 {
    let source = media.short_side();
    let aspect = f64::from(media.width.max(media.height)) / f64::from(source);
    let affordable_pixels = video_bps / (codec.good_bpp() * fps);
    let ideal = (affordable_pixels / aspect).sqrt() + 50.0;

    let mut steps: Vec<u32> = AUTO_LADDER.into_iter().filter(|&r| r < source).collect();
    steps.push(source);
    steps
        .iter()
        .rev()
        .copied()
        .find(|&r| f64::from(r) <= ideal)
        .unwrap_or(steps[0])
}

/// A smaller plan, after an encode came out `excess` times the target size.
pub fn shrink(media: &Media, s: &Settings, c: &Compression, excess: f64) -> Compression {
    let mut next = *c;
    next.video_bps = (c.video_bps / excess * 0.93).max(MIN_VIDEO_BPS / 2.0);
    // An encoder that misses by a lot is already at its lowest quality, so only
    // fewer pixels will help. A resolution the user picked is left alone.
    if excess > 1.05 && s.resolution.is_none() {
        let short = c.width.min(c.height);
        let wanted = f64::from(short) / excess.sqrt();
        let mut smaller = AUTO_LADDER.into_iter().rev().filter(|&r| r < short);
        let step = smaller.clone().find(|&r| f64::from(r) <= wanted).or_else(|| smaller.next_back());
        if let Some(step) = step {
            (next.width, next.height) = scaled_size(media, step);
            // The bitrate itself was right; the picture was just too big for it.
            next.video_bps = c.video_bps * 0.95;
        }
    }
    next
}

/// Size with the given short side, keeping the shape. Encoders need even numbers.
pub fn scaled_size(media: &Media, short: u32) -> (u32, u32) {
    let scale = f64::from(short) / f64::from(media.short_side());
    let even = |n: u32| ((f64::from(n) * scale / 2.0).round() as u32 * 2).max(2);
    if short >= media.short_side() {
        ((media.width & !1).max(2), (media.height & !1).max(2))
    } else {
        (even(media.width), even(media.height))
    }
}

pub fn quality(c: &Compression, codec: Codec) -> Quality {
    let bpp = c.video_bps / (f64::from(c.width) * f64::from(c.height) * c.fps);
    match bpp / codec.good_bpp() {
        r if r > 1.7 => Quality::Excellent,
        r if r > 1.0 => Quality::Good,
        r if r > 0.5 => Quality::Acceptable,
        r if r > 0.25 => Quality::Poor,
        _ => Quality::VeryPoor,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::media::AudioTrack;

    pub fn media(width: u32, height: u32) -> Media {
        Media {
            path: "in.mp4".into(),
            duration: 7200.0,
            width,
            height,
            fps: 30.0,
            video_codec: "h264".into(),
            video_stream: 0,
            audio: vec![AudioTrack { codec: "aac".into(), title: None }],
        }
    }

    fn size(m: &Media, s: &Settings, seconds: f64) -> (u32, u32) {
        let c = compression(m, s, seconds).unwrap();
        (c.width, c.height)
    }

    #[test]
    fn auto_keeps_the_source_size_when_the_budget_allows() {
        let s = Settings { target_mb: 500, ..Default::default() };
        for (w, h) in [(1920, 1080), (1080, 1920), (1920, 1200), (3440, 1440), (640, 352), (7680, 4320)] {
            assert_eq!(size(&media(w, h), &s, 10.0), (w, h));
        }
    }

    #[test]
    fn auto_downscales_when_the_budget_is_tight() {
        let s = Settings { target_mb: 8, ..Default::default() };
        let (_, landscape) = size(&media(1920, 1080), &s, 60.0);
        let (portrait, _) = size(&media(1080, 1920), &s, 60.0);
        assert!(landscape < 1080);
        assert_eq!(landscape, portrait);
    }

    #[test]
    fn manual_resolution_means_the_short_side() {
        let s = Settings { resolution: Some(720), ..Default::default() };
        assert_eq!(size(&media(1920, 1080), &s, 10.0), (1280, 720));
        assert_eq!(size(&media(1080, 1920), &s, 10.0), (720, 1280));
        // Never upscales.
        assert_eq!(size(&media(640, 480), &s, 10.0), (640, 480));
    }

    #[test]
    fn sizes_are_always_even() {
        let s = Settings { target_mb: 500, ..Default::default() };
        assert_eq!(size(&media(1365, 767), &s, 10.0), (1364, 766));
        let (w, h) = scaled_size(&media(1365, 767), 360);
        assert_eq!((w % 2, h % 2), (0, 0));
    }

    #[test]
    fn a_clip_that_cannot_fit_is_reported() {
        let m = media(1920, 1080);
        let s = Settings { target_mb: 8, ..Default::default() };
        let too_long = compression(&m, &s, 1800.0).unwrap_err();
        assert!(compression(&m, &s, too_long.max_seconds - 1.0).is_ok());
        assert!(compression(&m, &s, too_long.max_seconds + 1.0).is_err());
    }

    #[test]
    fn separate_tracks_share_the_budget() {
        let mut m = media(1920, 1080);
        m.audio.push(m.audio[0].clone());
        let one = Settings::default();
        let all = Settings { audio: Audio::All, ..Default::default() };
        let diff = compression(&m, &one, 60.0).unwrap().video_bps
            - compression(&m, &all, 60.0).unwrap().video_bps;
        assert!(diff > 96_000.0);
    }

    #[test]
    fn shrinking_lowers_the_resolution_only_when_it_may() {
        let m = media(1920, 1080);
        let auto = Settings { target_mb: 500, ..Default::default() };
        let c = compression(&m, &auto, 10.0).unwrap();
        assert_eq!(shrink(&m, &auto, &c, 1.02).height, 1080);
        assert_eq!(shrink(&m, &auto, &c, 1.10).height, 900);
        assert_eq!(shrink(&m, &auto, &c, 3.0).height, 540);
        let manual = Settings { resolution: Some(1080), ..auto };
        assert_eq!(shrink(&m, &manual, &c, 3.0).height, 1080);
    }

    #[test]
    fn fps_never_exceeds_the_source() {
        let m = media(1920, 1080);
        assert_eq!(output_fps(&m, &Settings { fps: Some(60), ..Default::default() }), 30.0);
        assert_eq!(output_fps(&m, &Settings { fps: Some(24), ..Default::default() }), 24.0);
    }
}
