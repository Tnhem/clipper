//! Preview tests on generated clips whose brightness encodes the frame number.

use crate::export_tests::Dir;
use crate::media::Media;
use crate::player::Player;
use std::time::{Duration, Instant};

/// Frame n is a flat grey of brightness 2n (up to 110 frames).
fn clip(dir: &Dir, fps: &str, seconds: f64, audio: &str) -> Media {
    dir.clip("in.mp4", &format!(
        "-f lavfi -i color=black:s=320x180:r={fps}:d={seconds},format=gray,geq=lum=2*N {audio} \
         -c:v libx264 -crf 1 -pix_fmt yuv420p -color_range pc -g 40 -c:a aac"
    ))
}

fn player(media: &Media) -> Player {
    Player::new(media, || Box::new(|| {}))
}

/// Run until the player is idle, and return the frame number on screen.
fn settle(p: &mut Player) -> Option<u32> {
    let started = Instant::now();
    let target = p.position();
    let mut shown = None;
    while started.elapsed() < Duration::from_secs(10) {
        p.update();
        if let Some(f) = p.take_frame() {
            shown = Some((f.rgba[f.width * f.height * 2] as f64 / 2.0).round() as u32);
            if (p.position() - target).abs() < 1e-6 && p.is_settled() {
                return shown;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    shown
}

#[test]
fn seeking_and_stepping_show_the_exact_frame() {
    let dir = Dir::new("seek");
    let m = clip(&dir, "30000/1001", 3.4, "");
    let mut p = player(&m);
    assert_eq!(settle(&mut p), Some(0));
    for n in [1, 39, 40, 41, 77, 100, 5] {
        p.seek(f64::from(n) / m.fps);
        assert_eq!(settle(&mut p), Some(n));
        p.step(1);
        assert_eq!(settle(&mut p), Some(n + 1));
        p.step(-1);
        assert_eq!(settle(&mut p), Some(n));
    }
    // Both ends are safe.
    p.seek(-5.0);
    assert_eq!(settle(&mut p), Some(0));
    p.seek(99.0);
    assert_eq!(settle(&mut p), Some(101));
}

#[test]
fn fast_scrubbing_ends_on_the_last_position() {
    let dir = Dir::new("scrub");
    let m = clip(&dir, "30", 3.0, "");
    let mut p = player(&m);
    settle(&mut p);
    for n in 0..60 {
        p.seek(f64::from(n) / 30.0);
        p.update();
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(settle(&mut p), Some(59));
}

#[test]
fn playback_keeps_real_time_and_stops_at_the_end() {
    let dir = Dir::new("play");
    let m = clip(&dir, "30", 3.0, "-f lavfi -i sine=d=3");
    let mut p = player(&m);
    settle(&mut p);
    p.play();
    while p.position() == 0.0 {
        p.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    let (started, first) = (Instant::now(), p.position());
    let mut worst: f64 = 0.0;
    let mut frames = 0;
    while p.is_playing() {
        assert!(started.elapsed() < Duration::from_secs(8), "never stopped");
        p.update();
        if p.take_frame().is_some() {
            frames += 1;
            worst = worst.max((p.position() - first - started.elapsed().as_secs_f64()).abs());
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(worst < 0.1, "drifted {worst:.3}s");
    assert!(frames > 75, "only {frames} frames shown");
    assert!((p.position() - 89.0 / 30.0).abs() < 1e-6);
    // Playing again starts over.
    p.play();
    assert_eq!(p.position(), 0.0);
}

#[test]
fn pausing_lands_on_a_source_frame() {
    let dir = Dir::new("pause");
    let m = clip(&dir, "120", 0.9, "");
    let mut p = player(&m);
    settle(&mut p);
    p.play();
    while p.position() < 0.3 {
        p.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    p.pause();
    let n = settle(&mut p).unwrap();
    assert!((f64::from(n) / 120.0 - p.position()).abs() < 1e-6);
    p.step(1);
    assert_eq!(settle(&mut p), Some(n + 1));
}
