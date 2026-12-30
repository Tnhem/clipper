//! Drives the real window contents through egui's test harness: clicks, keys, drags.

use crate::app::App;
use crate::export_tests::Dir;
use crate::media::probe;
use crate::plan::Mode;
use crate::widgets::TIMELINE_INSET;
use eframe::egui::{vec2, Event, Key, Modifiers, PointerButton, Pos2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CLIP: &str = "-f lavfi -i testsrc2=s=1280x720:r=30:d=10 -f lavfi -i sine=d=10 \
                    -c:v libx264 -preset ultrafast -pix_fmt yuv420p -c:a aac";

fn open(file: Option<PathBuf>) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(vec2(1240.0, 760.0))
        .build_eframe(move |cc| App::new(&cc.egui_ctx, file, false));
    until(&mut h, "ready", |a| a.is_ready());
    h.run_steps(3);
    h
}

fn until(h: &mut Harness<'static, App>, what: &str, done: impl Fn(&App) -> bool) {
    let started = Instant::now();
    while !done(h.state()) {
        assert!(started.elapsed() < Duration::from_secs(30), "timed out: {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(3));
    }
    h.step();
}

fn click(h: &mut Harness<'static, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn key(h: &mut Harness<'static, App>, key: Key) {
    h.key_press(key);
    h.run_steps(2);
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn trimming_with_the_keyboard_and_exporting() {
    let dir = Dir::new("ui-export");
    let m = dir.clip("in.mp4", CLIP);
    let mut h = open(Some(m.path.clone()));
    assert_eq!(h.state().range(), (0.0, 10.0));

    h.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    h.run_steps(2);
    key(&mut h, Key::Period);
    assert!(close(h.state().position(), 5.0 + 1.0 / 30.0));
    key(&mut h, Key::I);
    key(&mut h, Key::ArrowRight);
    key(&mut h, Key::O);
    // From frame 151 up to and including frame 166.
    let (start, end) = h.state().range();
    assert!(close(start, 151.0 / 30.0) && close(end, 167.0 / 30.0), "{start} {end}");

    click(&mut h, "Precise");
    assert_eq!(h.state_mut().settings().mode, Mode::Precise);
    // No ".mp4" typed: it's added.
    h.state_mut().export_to(dir.0.join("out"));
    until(&mut h, "export", |a| !a.is_exporting());
    let out = probe(&dir.0.join("out.mp4")).unwrap();
    assert!((out.duration - 16.0 / 30.0).abs() < 0.03, "{}", out.duration);
    h.get_by_label("Show in folder");
    click(&mut h, "Dismiss");
    assert!(h.query_by_label("Show in folder").is_none());
}

#[test]
fn the_cancel_button_works() {
    let dir = Dir::new("ui-cancel");
    let m = dir.clip("in.mp4", &CLIP.replace("d=10", "d=30").replace("1280x720", "1920x1080"));
    let mut h = open(Some(m.path));
    h.state_mut().export_to(dir.0.join("out.mp4"));
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(700) {
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(h.state().is_exporting());
    let clicked = Instant::now();
    h.get_by_label("Cancel").click();
    until(&mut h, "cancel", |a| !a.is_exporting());
    assert!(clicked.elapsed() < Duration::from_secs(1), "{:?}", clicked.elapsed());
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
    h.get_by_label("Export");
}

#[test]
fn marking_while_playing_uses_the_frame_on_screen() {
    let dir = Dir::new("ui-mark");
    let m = dir.clip("in.mp4", CLIP);
    let mut h = open(Some(m.path));
    key(&mut h, Key::Space);
    until(&mut h, "playing", |a| a.position() > 0.5);
    for _ in 0..5 {
        h.key_press(Key::I);
        h.step();
        // The step also advances playback, by one frame at most here.
        let gap = h.state().position() - h.state().range().0;
        assert!((0.0..0.07).contains(&gap), "{gap}");
        std::thread::sleep(Duration::from_millis(60));
    }
    key(&mut h, Key::Space);
    assert!(!h.state().is_playing());
}

#[test]
fn dragging_on_the_timeline() {
    let dir = Dir::new("ui-drag");
    let m = dir.clip("in.mp4", CLIP);
    let mut h = open(Some(m.path));
    let bar = h.get_by_label("Timeline").rect().shrink2(vec2(TIMELINE_INSET, 0.0));
    let at = |seconds: f32| Pos2::new(bar.left() + bar.width() * seconds / 10.0, bar.center().y);
    let drag = |h: &mut Harness<'static, App>, from: Pos2, to: Pos2| {
        h.event(Event::PointerMoved(from));
        h.step();
        for (pos, pressed) in [(from, true), (to, false)] {
            h.event(Event::PointerMoved(pos));
            h.step();
            h.event(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE });
            h.step();
        }
        h.run_steps(2);
    };
    let near = |a: f64, b: f64| (a - b).abs() < 0.05;

    drag(&mut h, at(0.0) - vec2(3.0, 0.0), at(2.0));
    drag(&mut h, at(10.0) + vec2(3.0, 0.0), at(7.0));
    let (start, end) = h.state().range();
    assert!(near(start, 2.0) && near(end, 7.0), "{start} {end}");
    drag(&mut h, at(4.0), at(5.0));
    assert!(near(h.state().position(), 5.0), "{}", h.state().position());
    // The ends can't cross.
    drag(&mut h, at(2.0) - vec2(3.0, 0.0), at(9.0));
    let (start, end) = h.state().range();
    assert!(start < end && near(start, 7.0), "{start} {end}");
}

#[test]
fn too_long_for_the_target_blocks_the_export() {
    let dir = Dir::new("ui-long");
    let m = dir.clip("in.mp4", "-f lavfi -i color=s=320x180:r=10:d=1800 -c:v libx264 -preset ultrafast");
    let mut h = open(Some(m.path));
    h.state_mut().settings().target_mb = 8;
    h.run_steps(2);
    assert!(h.query_by_label_contains("Too long for 8 MB").is_some());
    assert!(h.get_by_label("Export").accesskit_node().is_disabled());
    h.state_mut().settings().target_mb = 100;
    h.run_steps(2);
    assert!(!h.get_by_label("Export").accesskit_node().is_disabled());
}

#[test]
fn a_file_that_is_not_a_video() {
    let dir = Dir::new("ui-bad");
    let path = dir.0.join("notes.mp4");
    std::fs::write(&path, "hello").unwrap();
    let h = open(Some(path));
    h.get_by_label("Couldn't open this file");
    h.get_by_label("Open a video");
}
