//! End-to-end export tests on generated clips. They need ffmpeg and an NVIDIA GPU.

use crate::export::{detect_support, Job, Outcome, Request, Support};
use crate::media::{probe, Media};
use crate::plan::{Audio, Codec, Mode, Settings};
use crate::process::command;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A folder for one test, removed when the test ends.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let path = std::env::temp_dir().join(format!("clipper-test-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Dir(path)
    }

    /// Make a clip with ffmpeg and probe it.
    pub fn clip(&self, name: &str, args: &str) -> Media {
        let path = self.0.join(name);
        let out = command("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(args.split_whitespace())
            .arg(&path)
            .current_dir(&self.0)
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        probe(&path).unwrap()
    }

    fn files(&self) -> usize {
        std::fs::read_dir(&self.0).unwrap().count()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const X264: &str = "-c:v libx264 -preset ultrafast -pix_fmt yuv420p";

fn request(media: &Media, dir: &Dir, settings: Settings, start: f64, end: f64) -> Request {
    Request {
        media: media.clone(),
        settings,
        start,
        end,
        output: dir.0.join("out.mp4"),
        support: Support::Full,
    }
}

fn finish(mut job: Job) -> Outcome {
    let started = Instant::now();
    loop {
        if let Some(outcome) = job.poll() {
            return outcome;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "export hung");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn export(r: Request) -> (Media, u64) {
    match finish(Job::start(r, || {})) {
        Outcome::Done { path, bytes, over_target } => {
            assert!(!over_target, "{bytes} bytes");
            (probe(&path).unwrap(), bytes)
        }
        other => panic!("{other:?}"),
    }
}

fn ffprobe(path: &Path, args: &str) -> String {
    let out = command("ffprobe")
        .args(["-v", "error", "-of", "csv=p=0"])
        .args(args.split_whitespace())
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A hash per decoded frame, for comparing which frames came out.
fn frame_hashes(path: &Path, args: &str) -> Vec<String> {
    let out = command("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(args.split_whitespace())
        .args(["-map", "0:v:0", "-f", "framemd5", "-"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.rsplit(',').next().unwrap().trim().to_string())
        .collect()
}

#[test]
fn cancel_stops_at_once_and_leaves_nothing_behind() {
    let dir = Dir::new("cancel");
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=1920x1080:r=60:d=30 {X264}"));
    let output = dir.0.join("out.mp4");
    std::fs::write(&output, "an older export").unwrap();

    let mut job = Job::start(request(&m, &dir, Settings::default(), 0.0, 30.0), || {});
    while job.progress().fraction == 0.0 {
        assert!(job.poll().is_none(), "finished before it could be cancelled");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(dir.files(), 3);
    let clicked = Instant::now();
    job.cancel();
    assert_eq!(finish(job), Outcome::Cancelled);
    assert!(clicked.elapsed() < Duration::from_secs(1), "{:?}", clicked.elapsed());
    assert_eq!(dir.files(), 2);
    assert_eq!(std::fs::read_to_string(&output).unwrap(), "an older export");
}

#[test]
fn cancel_before_ffmpeg_starts() {
    let dir = Dir::new("cancel-early");
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=640x360:r=30:d=5 {X264}"));
    let job = Job::start(request(&m, &dir, Settings::default(), 0.0, 5.0), || {});
    job.cancel();
    assert_eq!(finish(job), Outcome::Cancelled);
    assert_eq!(dir.files(), 1);
}

#[test]
fn rotated_phone_video_keeps_its_resolution() {
    let dir = Dir::new("rotated");
    dir.clip("flat.mp4", &format!("-f lavfi -i testsrc2=s=1920x1080:r=30:d=2 {X264}"));
    let m = dir.clip("in.mp4", "-display_rotation 90 -i flat.mp4 -c copy");
    assert_eq!((m.width, m.height), (1080, 1920));

    let s = Settings { resolution: Some(720), ..Default::default() };
    let (out, _) = export(request(&m, &dir, s, 0.0, 2.0));
    assert_eq!((out.width, out.height), (720, 1280));
    let (out, _) = export(request(&m, &dir, Settings::default(), 0.0, 2.0));
    assert_eq!((out.width, out.height), (1080, 1920));
}

#[test]
fn cuts_are_frame_accurate() {
    let dir = Dir::new("accurate");
    // 29.97 fps, where frame times don't round neatly.
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=320x240:r=30000/1001:d=6 {X264} -g 90"));
    let frame = |n: u32| f64::from(n) / m.fps;
    for (first, last) in [(0, 30), (59, 100), (100, 101)] {
        let s = Settings { mode: Mode::Precise, codec: Codec::H264, ..Default::default() };
        let r = request(&m, &dir, s, frame(first), frame(last));
        let output = r.output.clone();
        export(r);
        assert_eq!(frame_hashes(&output, "").len(), (last - first) as usize, "{first}..{last}");

        // The first frame out must look like the source's `first`, not a neighbour.
        let similarity = |n: u32| -> f64 {
            let graph = format!("[0:v]select=eq(n\\,{n}),setpts=0[a];[1:v]select=eq(n\\,0),setpts=0[b];[a][b]psnr");
            let out = command("ffmpeg")
                .args(["-hide_banner", "-i"]).arg(&m.path).arg("-i").arg(&output)
                .args(["-lavfi", &graph, "-frames:v", "1", "-f", "null", "-"])
                .output().unwrap();
            let log = String::from_utf8_lossy(&out.stderr).into_owned();
            let value = log.split("average:").nth(1).and_then(|s| s.split_whitespace().next());
            value.unwrap_or_else(|| panic!("{log}")).parse().unwrap()
        };
        let here = similarity(first);
        assert!(here > similarity(first + 1) + 1.0, "{first}");
        assert!(first == 0 || here > similarity(first - 1) + 1.0, "{first}");
    }
}

#[test]
fn compressed_files_stay_under_the_target() {
    let dir = Dir::new("size");
    // Moving noise is close to the worst case for an encoder.
    let m = dir.clip(
        "in.mp4",
        "-f lavfi -i testsrc2=s=1280x720:r=30:d=20,noise=alls=60:allf=t -f lavfi -i anoisesrc=d=20 \
         -c:v libx264 -preset ultrafast -crf 30 -pix_fmt yuv420p -c:a aac",
    );
    for codec in Codec::ALL {
        let s = Settings { codec, target_mb: 8, ..Default::default() };
        let (_, bytes) = export(request(&m, &dir, s, 0.0, 20.0));
        let share = bytes as f64 / (8.0 * 1024.0 * 1024.0);
        assert!((0.6..=1.0).contains(&share), "{codec:?} used {share:.2} of the target");
    }
}

#[test]
fn the_longest_allowed_clip_still_fits() {
    let dir = Dir::new("long");
    let m = dir.clip("in.mp4", &format!(
        "-f lavfi -i testsrc2=s=640x360:r=30:d=540 -f lavfi -i anoisesrc=d=540 {X264} -c:a aac"
    ));
    let s = Settings { target_mb: 8, ..Default::default() };
    let longest = crate::plan::compression(&m, &s, 1e9).unwrap_err().max_seconds;
    assert!((400.0..540.0).contains(&longest), "{longest}");
    export(request(&m, &dir, s, 0.0, longest - 0.1));
}

#[test]
fn h265_is_tagged_for_apple_players() {
    let dir = Dir::new("hvc1");
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=640x360:r=30:d=1 {X264}"));
    let (out, _) = export(request(&m, &dir, Settings::default(), 0.0, 1.0));
    let tag = |p: &Path| ffprobe(p, "-select_streams v -show_entries stream=codec_tag_string");
    assert_eq!(tag(&out.path), "hvc1");

    let hev1 = dir.clip("hev1.mp4", "-i out.mp4 -c copy -tag:v hev1");
    let s = Settings { mode: Mode::Lossless, ..Default::default() };
    let (out, _) = export(request(&hev1, &dir, s, 0.0, 1.0));
    assert_eq!(tag(&out.path), "hvc1");
}

#[test]
fn audio_tracks_can_be_picked_mixed_or_kept() {
    let dir = Dir::new("tracks");
    let m = dir.clip("in.mkv", &format!(
        "-f lavfi -i testsrc2=s=640x360:r=30:d=2 -f lavfi -i sine=300:d=2 -f lavfi -i sine=3000:d=2 \
         -map 0 -map 1 -map 2 {X264} -c:a aac"
    ));
    assert_eq!(m.audio.len(), 2);
    // Loudness around one tone, to tell which track ended up in the file.
    let tone = |path: &Path, hz: u32| -> f64 {
        let out = command("ffmpeg").args(["-hide_banner", "-i"]).arg(path)
            .args(["-map", "0:a:0", "-af", &format!("bandpass=f={hz}:w=50,volumedetect"), "-f", "null", "-"])
            .output().unwrap();
        let log = String::from_utf8_lossy(&out.stderr).into_owned();
        log.split("mean_volume:").nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap()
    };
    for mode in [Mode::Lossless, Mode::Precise, Mode::Compress] {
        for (audio, tracks, low, high) in [
            (Audio::Off, 0, false, false),
            (Audio::Track(0), 1, true, false),
            (Audio::Track(1), 1, false, true),
            (Audio::Mix, 1, true, true),
            (Audio::All, 2, true, false),
        ] {
            let s = Settings { mode, audio, ..Default::default() };
            let (out, _) = export(request(&m, &dir, s, 0.0, 2.0));
            assert_eq!(out.audio.len(), tracks, "{mode:?} {audio:?}");
            if tracks > 0 {
                assert_eq!(tone(&out.path, 300) > -30.0, low, "{mode:?} {audio:?} low");
                assert_eq!(tone(&out.path, 3000) > -30.0, high, "{mode:?} {audio:?} high");
            }
        }
    }
}

#[test]
fn lossless_copies_from_the_keyframe_and_fixes_odd_audio() {
    let dir = Dir::new("lossless");
    let m = dir.clip("in.mov", &format!(
        "-f lavfi -i testsrc2=s=640x360:r=30:d=6 -f lavfi -i sine=d=6 {X264} -g 30 -c:a pcm_s16le"
    ));
    let s = Settings { mode: Mode::Lossless, ..Default::default() };
    let r = request(&m, &dir, s, 2.0, 4.0);
    let output = r.output.clone();
    let (out, _) = export(r);
    assert_eq!(out.audio[0].codec, "aac");
    assert_eq!(out.video_codec, "h264");
    let source = frame_hashes(&m.path, "");
    assert_eq!(frame_hashes(&output, "")[..60], source[60..120]);
}

#[test]
fn odd_sizes_and_lower_frame_rates_work() {
    let dir = Dir::new("odd");
    let m = dir.clip("in.mkv", "-f lavfi -i testsrc2=s=641x361:r=60:d=2 -c:v ffv1 -pix_fmt yuv444p");
    for mode in [Mode::Precise, Mode::Compress] {
        for codec in Codec::ALL {
            let s = Settings { mode, codec, fps: Some(30), ..Default::default() };
            let (out, _) = export(request(&m, &dir, s, 0.0, 2.0));
            assert_eq!((out.width, out.height, out.fps), (640, 360, 30.0), "{mode:?} {codec:?}");
        }
    }
}

#[test]
fn failures_are_reported_and_cleaned_up() {
    let dir = Dir::new("failures");
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=640x360:r=30:d=2 {X264}"));

    let mut r = request(&m, &dir, Settings::default(), 0.0, 2.0);
    r.output = m.path.clone();
    let before = std::fs::read(&m.path).unwrap();
    assert!(matches!(finish(Job::start(r, || {})), Outcome::Failed(e) if e.contains("original")));
    assert_eq!(std::fs::read(&m.path).unwrap(), before);

    std::fs::write(&m.path, "not a video").unwrap();
    let r = request(&m, &dir, Settings::default(), 0.0, 2.0);
    assert!(matches!(finish(Job::start(r, || {})), Outcome::Failed(e) if e.contains("Invalid data")));
    assert_eq!(dir.files(), 1);
}

#[test]
fn a_locked_destination_does_not_lose_the_export() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = Dir::new("locked");
    let m = dir.clip("in.mp4", &format!("-f lavfi -i testsrc2=s=640x360:r=30:d=1 {X264}"));
    let output = dir.0.join("out.mp4");
    std::fs::write(&output, "open in a player").unwrap();
    let _open = std::fs::OpenOptions::new().read(true).share_mode(1).open(&output).unwrap();
    let (out, _) = export(request(&m, &dir, Settings::default(), 0.0, 1.0));
    assert_eq!(out.file_name(), "out (2).mp4");
}

#[test]
fn this_pc_supports_the_encoders() {
    for codec in Codec::ALL {
        assert_eq!(detect_support(codec), Support::Full, "{codec:?}");
    }
}
