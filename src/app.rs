//! The window: state, shortcuts and layout.

use crate::export::{detect_support, Job, Outcome, Request, Support};
use crate::media::{self, Media};
use crate::plan::{self, Audio, Codec, Mode, Settings};
use crate::player::Player;
use crate::theme;
use crate::widgets::{self, Icon, Part, TimelineEvent};
use eframe::egui::{
    self, Align, Color32, ComboBox, Context, Event, Key, Layout, Margin, Rect, RichText, Sense,
    TextureHandle, TextureOptions, Ui,
};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;
use std::time::Duration;

const VIDEO_EXTENSIONS: [&str; 9] = ["mp4", "mov", "mkv", "avi", "webm", "m4v", "wmv", "flv", "ts"];

/// Results from background threads.
enum Message {
    Ffmpeg(bool),
    Support(Codec, Support),
    Loaded(PathBuf, Result<Media, String>),
}

struct Clip {
    media: Media,
    player: Player,
    texture: Option<TextureHandle>,
    /// The part to export. `end` is where the last frame stops being shown.
    start: f64,
    end: f64,
    /// Playback was interrupted by dragging and should carry on afterwards.
    resume: bool,
}

enum Notice {
    Saved { path: PathBuf, text: String },
    Warning { path: PathBuf, text: String },
    Error { title: &'static str, text: String },
}

pub struct App {
    ctx: Context,
    sender: Sender<Message>,
    messages: Receiver<Message>,
    /// `None` until checked.
    ffmpeg: Option<bool>,
    /// What the GPU can do, per codec in `Codec::ALL` order.
    support: [Option<Support>; 3],
    loading: Option<PathBuf>,
    clip: Option<Clip>,
    settings: Settings,
    job: Option<Job>,
    notice: Option<Notice>,
}

impl App {
    pub fn new(ctx: &Context, file: Option<PathBuf>) -> App {
        theme::apply(ctx);
        let (sender, messages) = channel();
        let app_sender = sender.clone();
        let wake = ctx.clone();
        thread::spawn(move || {
            let available = media::ffmpeg_available();
            let _ = sender.send(Message::Ffmpeg(available));
            wake.request_repaint();
            for codec in Codec::ALL {
                let support = if available { detect_support(codec) } else { Support::No };
                let _ = sender.send(Message::Support(codec, support));
                wake.request_repaint();
            }
        });
        let mut app = App {
            ctx: ctx.clone(),
            sender: app_sender,
            messages,
            ffmpeg: None,
            support: [None; 3],
            loading: None,
            clip: None,
            settings: Settings::default(),
            job: None,
            notice: None,
        };
        if let Some(file) = file {
            app.load(file);
        }
        app
    }

    // ---------- actions ----------

    pub fn load(&mut self, path: PathBuf) {
        if self.job.is_some() {
            return;
        }
        if let Some(clip) = &mut self.clip {
            clip.player.pause();
        }
        self.notice = None;
        self.loading = Some(path.clone());
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        thread::spawn(move || {
            let result = media::probe(&path);
            let _ = sender.send(Message::Loaded(path, result));
            ctx.request_repaint();
        });
    }

    fn browse(&mut self, frame: &eframe::Frame) {
        if let Some(clip) = &mut self.clip {
            clip.player.pause();
        }
        let picked = rfd::FileDialog::new()
            .set_parent(frame)
            .add_filter("Video", &VIDEO_EXTENSIONS)
            .add_filter("All files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.load(path);
        }
    }

    fn ask_where_to_export(&mut self, frame: &eframe::Frame) {
        let Some(clip) = &mut self.clip else { return };
        clip.player.pause();
        let suffix = match self.settings.mode {
            Mode::Lossless => "cut".to_string(),
            Mode::Precise => "trim".to_string(),
            Mode::Compress => format!("{}mb", self.settings.target_mb),
        };
        let stem = clip.media.path.file_stem().unwrap_or_default().to_string_lossy();
        let mut dialog = rfd::FileDialog::new()
            .set_parent(frame)
            .set_file_name(format!("{stem}_{suffix}.mp4"))
            .add_filter("MP4", &["mp4"]);
        if let Some(folder) = clip.media.path.parent() {
            dialog = dialog.set_directory(folder);
        }
        if let Some(path) = dialog.save_file() {
            self.export_to(path);
        }
    }

    pub fn export_to(&mut self, mut output: PathBuf) {
        let Some(clip) = &mut self.clip else { return };
        clip.player.pause();
        if !output.extension().is_some_and(|e| e.eq_ignore_ascii_case("mp4")) {
            output.as_mut_os_string().push(".mp4");
        }
        let request = Request {
            media: clip.media.clone(),
            settings: self.settings.clone(),
            start: clip.start,
            end: clip.end,
            output,
            support: self.support_for(self.settings.codec).unwrap_or(Support::Full),
        };
        self.notice = None;
        let ctx = self.ctx.clone();
        self.job = Some(Job::start(request, move || ctx.request_repaint()));
    }

    fn support_for(&self, codec: Codec) -> Option<Support> {
        self.support[codec as usize]
    }

    /// Why exporting isn't possible right now, if it isn't.
    fn blocker(&self) -> Option<String> {
        let clip = self.clip.as_ref()?;
        if self.settings.mode != Mode::Lossless {
            match self.support_for(self.settings.codec) {
                None => return Some("Checking your graphics card…".into()),
                Some(Support::No) => {
                    return Some("No NVIDIA encoder found. Lossless still works.".into())
                }
                _ => {}
            }
        }
        if self.settings.mode == Mode::Compress {
            if let Err(too_long) = plan::compression(&clip.media, &self.settings, clip.end - clip.start) {
                return Some(format!(
                    "Too long for {} MB. The most that fits is {}.",
                    self.settings.target_mb,
                    clock(too_long.max_seconds.floor(), false),
                ));
            }
        }
        None
    }

    // ---------- events ----------

    fn handle_messages(&mut self) {
        while let Ok(message) = self.messages.try_recv() {
            match message {
                Message::Ffmpeg(ok) => self.ffmpeg = Some(ok),
                Message::Support(codec, support) => {
                    self.support[codec as usize] = Some(support);
                    // Once all are known, don't leave an unusable codec selected.
                    if self.support.iter().all(Option::is_some)
                        && self.support_for(self.settings.codec) == Some(Support::No)
                    {
                        let usable = |c: &Codec| self.support_for(*c) != Some(Support::No);
                        if let Some(codec) = Codec::ALL.into_iter().find(usable) {
                            self.settings.codec = codec;
                        }
                    }
                }
                Message::Loaded(path, result) if self.loading.as_ref() == Some(&path) => {
                    self.loading = None;
                    match result {
                        Ok(media) => self.show_clip(media),
                        Err(text) => {
                            self.notice = Some(Notice::Error { title: "Couldn't open this file", text });
                        }
                    }
                }
                Message::Loaded(..) => {} // Something newer was opened meanwhile.
            }
        }

        if let Some(outcome) = self.job.as_mut().and_then(Job::poll) {
            self.job = None;
            self.notice = match outcome {
                Outcome::Cancelled => None,
                Outcome::Failed(text) => Some(Notice::Error { title: "Export failed", text }),
                Outcome::Done { path, bytes, over_target } => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    let size = bytes as f64 / (1024.0 * 1024.0);
                    Some(if over_target {
                        let text = format!(
                            "Saved {name}, but it's {size:.1} MB. Try a lower resolution or a shorter clip."
                        );
                        Notice::Warning { path, text }
                    } else {
                        Notice::Saved { path, text: format!("Saved {name}, {size:.1} MB") }
                    })
                }
            };
        }
    }

    fn show_clip(&mut self, media: Media) {
        let s = &mut self.settings;
        s.audio = Audio::Track(0);
        s.resolution = s.resolution.filter(|&r| r < media.short_side());
        s.fps = s.fps.filter(|&f| f64::from(f) < media.fps_or_default() - 0.1);
        let ctx = self.ctx.clone();
        let player = Player::new(&media, move || {
            let ctx = ctx.clone();
            Box::new(move || ctx.request_repaint())
        });
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} - Clipper", media.file_name())));
        self.clip = Some(Clip { start: 0.0, end: media.duration, player, texture: None, resume: false, media });
    }

    fn handle_input(&mut self, frame: &eframe::Frame) {
        let dropped = self.ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone()));
        if let Some(path) = dropped {
            self.load(path);
        }
        if self.ctx.input(|i| i.modifiers.command && i.key_pressed(Key::O)) && self.job.is_none() {
            self.browse(frame);
            return;
        }
        // Typing a number shouldn't move the video.
        if self.ctx.egui_wants_keyboard_input() {
            return;
        }
        let Some(clip) = &mut self.clip else { return };
        for event in self.ctx.input(|i| i.events.clone()) {
            let Event::Key { key, pressed: true, repeat, modifiers, .. } = event else { continue };
            if modifiers.command || modifiers.alt {
                continue;
            }
            let jump = if modifiers.shift { 5.0 } else { 0.5 };
            match key {
                Key::Space if !repeat => clip.player.toggle(),
                Key::ArrowLeft => clip.player.seek(clip.player.position() - jump),
                Key::ArrowRight => clip.player.seek(clip.player.position() + jump),
                Key::Comma => clip.player.step(-1),
                Key::Period => clip.player.step(1),
                Key::I => clip.set_start(clip.player.position()),
                Key::O => clip.set_last_frame(clip.player.position()),
                _ => {}
            }
        }
    }
}

impl Clip {
    fn frame_time(&self) -> f64 {
        1.0 / self.media.fps_or_default()
    }

    fn set_start(&mut self, time: f64) {
        self.start = self.player.snap(time).min(self.end - self.frame_time()).max(0.0);
    }

    /// End the clip after the frame shown at `time`.
    fn set_last_frame(&mut self, time: f64) {
        let last = self.player.snap(time);
        let end = if last >= self.player.last_frame_time() - 1e-6 {
            self.media.duration
        } else {
            last + self.frame_time()
        };
        self.end = end.max(self.start + self.frame_time()).min(self.media.duration);
    }

    fn last_frame(&self) -> f64 {
        self.player.snap(self.end - self.frame_time())
    }

    fn on_timeline(&mut self, event: TimelineEvent) {
        match event {
            TimelineEvent::Grab => {
                self.resume = self.player.is_playing();
                self.player.pause();
            }
            TimelineEvent::Move(Part::Playhead, time) => self.player.seek(time),
            // While trimming, show the frame being trimmed to.
            TimelineEvent::Move(Part::Start, time) => {
                self.set_start(time);
                self.player.seek(self.start);
            }
            TimelineEvent::Move(Part::End, time) => {
                self.set_last_frame(time - self.frame_time());
                self.player.seek(self.last_frame());
            }
            TimelineEvent::Release => {
                if std::mem::take(&mut self.resume) {
                    self.player.play();
                }
            }
        }
    }
}

// ---------- layout ----------

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.handle_messages();
        self.handle_input(frame);

        let panel = egui::Frame::new().fill(theme::BACKGROUND).inner_margin(Margin::symmetric(16, 12));
        if self.clip.is_some() {
            egui::Panel::bottom("controls")
                .frame(panel)
                .show_separator_line(false)
                .resizable(false)
                .show(ui, |ui| {
                    self.transport(ui);
                    if self.job.is_some() {
                        self.exporting(ui);
                    } else {
                        self.options(ui, frame);
                    }
                    self.notice(ui);
                });
        } else if self.notice.is_some() {
            egui::Panel::bottom("notice")
                .frame(panel)
                .show_separator_line(false)
                .resizable(false)
                .show(ui, |ui| self.notice(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BACKGROUND))
            .show(ui, |ui| match self.clip {
                Some(_) => self.video(ui),
                None => self.welcome(ui, frame),
            });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Stops ffmpeg and deletes the unfinished file.
        self.job = None;
        self.clip = None;
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BACKGROUND.to_normalized_gamma_f32()
    }
}

impl App {
    fn welcome(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let area = ui.max_rect();
        let response = ui.interact(area, ui.id().with("open"), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Open a video"));
        let dragging = ui.input(|i| !i.raw.hovered_files.is_empty());
        let (title, hint) = if self.ffmpeg == Some(false) {
            ("FFmpeg isn't installed", "Run  winget install Gyan.FFmpeg  in a terminal, then restart Clipper.")
        } else if self.loading.is_some() {
            ("Opening…", "")
        } else {
            ("Drop a video here", "or click to choose one")
        };
        let color = if dragging { theme::ACCENT } else { theme::TEXT };
        let p = ui.painter();
        let center = area.center();
        p.text(center, egui::Align2::CENTER_BOTTOM, title, egui::FontId::proportional(18.0), color);
        let below = center + egui::vec2(0.0, 6.0);
        p.text(below, egui::Align2::CENTER_TOP, hint, egui::FontId::proportional(13.0), theme::MUTED);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && self.ffmpeg != Some(false) {
            self.browse(frame);
        }
    }

    fn video(&mut self, ui: &mut Ui) {
        let Some(clip) = &mut self.clip else { return };
        if let Some(delay) = clip.player.update() {
            // egui takes one frame's time off the delay, which would turn these short waits
            // into redrawing nonstop. Add it back.
            let frame_time = ui.input(|i| i.predicted_dt);
            ui.ctx().request_repaint_after(delay + Duration::from_secs_f32(frame_time));
        }
        if let Some(frame) = clip.player.take_frame() {
            // Video is opaque, so the slow per-pixel alpha conversion can be skipped.
            let image = egui::ColorImage::from_rgba_premultiplied([frame.width, frame.height], &frame.rgba);
            match &mut clip.texture {
                Some(texture) => texture.set(image, TextureOptions::LINEAR),
                None => clip.texture = Some(ui.ctx().load_texture("video", image, TextureOptions::LINEAR)),
            }
        }
        if let Some(text) = clip.player.error.take() {
            self.notice = Some(Notice::Error { title: "Couldn't play this file", text });
        }

        let area = ui.max_rect();
        let response = ui.interact(area, ui.id().with("video"), Sense::click());
        if let Some(texture) = &clip.texture {
            let size = egui::vec2(clip.media.width as f32, clip.media.height as f32);
            let scale = (area.width() / size.x).min(area.height() / size.y);
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            let rect = Rect::from_center_size(area.center(), size * scale);
            ui.painter().image(texture.id(), rect, uv, Color32::WHITE);
        }
        if response.clicked() {
            clip.player.toggle();
        }
    }

    fn transport(&mut self, ui: &mut Ui) {
        let Some(clip) = &mut self.clip else { return };
        let now = clip.player.position();
        for event in widgets::timeline(ui, clip.media.duration, now, clip.start, clip.end) {
            clip.on_timeline(event);
        }

        ui.columns(3, |columns| {
            columns[0].horizontal(|ui| {
                if widgets::icon_button(ui, Icon::MarkIn, "Start here (I)").clicked() {
                    clip.set_start(now);
                }
                if link(ui, &clock(clip.start, true), "Go to the start of the clip") {
                    clip.player.seek(clip.start);
                }
            });
            columns[1].with_layout(Layout::top_down(Align::Center), |ui| {
                // Three buttons and two gaps, centred by hand.
                let width = 3.0 * 32.0 + 2.0 * ui.spacing().item_spacing.x;
                ui.allocate_ui(egui::vec2(width, theme::CONTROL_HEIGHT), |ui| {
                    ui.horizontal(|ui| {
                        if widgets::icon_button(ui, Icon::PreviousFrame, "Previous frame (,)").clicked() {
                            clip.player.step(-1);
                        }
                        let (icon, name) = if clip.player.is_playing() {
                            (Icon::Pause, "Pause (Space)")
                        } else {
                            (Icon::Play, "Play (Space)")
                        };
                        if widgets::icon_button(ui, icon, name).clicked() {
                            clip.player.toggle();
                        }
                        if widgets::icon_button(ui, Icon::NextFrame, "Next frame (.)").clicked() {
                            clip.player.step(1);
                        }
                    });
                });
                ui.label(RichText::new(clock(now, true)).color(theme::MUTED).small());
            });
            let row = egui::vec2(columns[2].available_width(), theme::CONTROL_HEIGHT);
            columns[2].allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                if widgets::icon_button(ui, Icon::MarkOut, "End here (O)").clicked() {
                    clip.set_last_frame(now);
                }
                if link(ui, &clock(clip.end, true), "Go to the end of the clip") {
                    clip.player.seek(clip.last_frame());
                }
            });
        });
    }

    fn options(&mut self, ui: &mut Ui, frame: &eframe::Frame) {
        let blocker = self.blocker();
        let mut export = false;
        let mut open = false;

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 18.0;
            for (mode, name, hint) in [
                (Mode::Compress, "Compress", "Cut and shrink to a file size"),
                (Mode::Precise, "Precise", "Cut on the exact frame, at high quality"),
                (Mode::Lossless, "Lossless", "Cut instantly without re-encoding, starting at the nearest keyframe before your start point"),
            ] {
                if widgets::tab(ui, self.settings.mode == mode, name).on_hover_text(hint).clicked() {
                    self.settings.mode = mode;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let button = widgets::primary_button(ui, blocker.is_none() && self.loading.is_none(), "Export");
                export = button.clicked();
                if let Some(reason) = &blocker {
                    button.on_disabled_hover_text(reason);
                }
                open = ui.button("Open…").on_hover_text("Open another video (Ctrl+O)").clicked();
            });
        });

        ui.horizontal(|ui| {
            self.choices(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (text, color) = match blocker {
                    Some(reason) => (reason, theme::WARNING),
                    None => (self.summary(), theme::MUTED),
                };
                ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
            });
        });

        if open {
            self.browse(frame);
        } else if export {
            self.ask_where_to_export(frame);
        }
    }

    /// The dropdowns, limited to what the current mode uses.
    fn choices(&mut self, ui: &mut Ui) {
        let support = self.support;
        let Some(clip) = &mut self.clip else { return };
        let (media, s) = (&clip.media, &mut self.settings);

        if s.mode == Mode::Compress {
            combo(ui, "size", &format!("{} MB", s.target_mb), |ui| {
                for mb in plan::TARGET_SIZES {
                    ui.selectable_value(&mut s.target_mb, mb, format!("{mb} MB"));
                }
            });
            let auto = plan::compression(media, &Settings { resolution: None, ..s.clone() }, clip.end - clip.start)
                .map_or("Auto".to_string(), |c| format!("Auto ({}p)", c.width.min(c.height)));
            let current = s.resolution.map_or(auto.clone(), |r| format!("{r}p"));
            combo(ui, "resolution", &current, |ui| {
                ui.selectable_value(&mut s.resolution, None, auto);
                for r in plan::RESOLUTIONS.into_iter().filter(|&r| r < media.short_side()) {
                    ui.selectable_value(&mut s.resolution, Some(r), format!("{r}p"));
                }
            });
        }
        if s.mode != Mode::Lossless {
            let source = format!("{:.0} fps", media.fps_or_default());
            let current = s.fps.map_or(source.clone(), |f| format!("{f} fps"));
            combo(ui, "fps", &current, |ui| {
                ui.selectable_value(&mut s.fps, None, source);
                let lower = |f: &u32| f64::from(*f) < media.fps_or_default() - 0.1;
                for f in plan::FRAME_RATES.into_iter().rev().filter(lower) {
                    ui.selectable_value(&mut s.fps, Some(f), format!("{f} fps"));
                }
            });
            combo(ui, "codec", s.codec.label(), |ui| {
                for codec in Codec::ALL {
                    let usable = support[codec as usize] != Some(Support::No);
                    let hint = match codec {
                        Codec::H264 => "Plays everywhere",
                        Codec::H265 => "Better quality at the same size",
                        Codec::Av1 => "Best quality at the same size, but older devices can't play it",
                    };
                    ui.add_enabled_ui(usable, |ui| {
                        ui.selectable_value(&mut s.codec, codec, codec.label())
                            .on_hover_text(hint)
                            .on_disabled_hover_text("Your graphics card can't encode this");
                    });
                }
            });
        }

        if media.audio.is_empty() {
            return;
        }
        let several = media.audio.len() > 1;
        let track_name = |i: usize| match &media.audio[i].title {
            _ if !several => "Audio".to_string(),
            Some(title) => format!("Track {}: {title}", i + 1),
            None => format!("Track {}", i + 1),
        };
        let name = |audio: Audio| match audio {
            Audio::Off => "No audio".to_string(),
            Audio::Track(i) => track_name(i),
            Audio::Mix => "Mix all tracks".into(),
            Audio::All => "Keep all tracks".into(),
        };
        combo(ui, "audio", &name(s.audio), |ui| {
            let mut choices: Vec<Audio> = (0..media.audio.len()).map(Audio::Track).collect();
            if several {
                choices.extend([Audio::Mix, Audio::All]);
            }
            choices.push(Audio::Off);
            for audio in choices {
                ui.selectable_value(&mut s.audio, audio, name(audio));
            }
        });
        clip.player.audio = s.audio;
        if s.audio != Audio::Off {
            let gain = egui::DragValue::new(&mut s.gain_db)
                .range(-30.0..=20.0)
                .speed(0.1)
                .max_decimals(1)
                .suffix(" dB");
            ui.add(gain).on_hover_text("Volume change. Drag, or click to type.");
        }
    }

    fn summary(&self) -> String {
        let Some(clip) = &self.clip else { return String::new() };
        let length = clock(clip.end - clip.start, true);
        match self.settings.mode {
            Mode::Compress => match plan::compression(&clip.media, &self.settings, clip.end - clip.start) {
                Ok(c) => format!(
                    "{length}  ·  {}×{}  ·  {}  ·  {}",
                    c.width,
                    c.height,
                    bitrate(c.video_bps),
                    plan::quality(&c, self.settings.codec).label(),
                ),
                Err(_) => length,
            },
            _ => format!("{length}  ·  {}×{}", clip.media.width, clip.media.height),
        }
    }

    fn exporting(&mut self, ui: &mut Ui) {
        let Some(job) = &self.job else { return };
        let progress = job.progress();
        widgets::progress_bar(ui, progress.fraction as f32);
        ui.horizontal(|ui| {
            let mut text = match progress.retry {
                0 => format!("Exporting  {:.0}%", progress.fraction * 100.0),
                _ => format!("Came out too big, trying again  {:.0}%", progress.fraction * 100.0),
            };
            if let Some(left) = progress.seconds_left {
                text += &format!("  ·  {} left  ·  {:.1}×", clock(left.ceil(), false), progress.speed);
            }
            ui.label(text);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Cancel").clicked() {
                    job.cancel();
                }
            });
        });
    }

    fn notice(&mut self, ui: &mut Ui) {
        let Some(notice) = &self.notice else { return };
        let mut close = false;
        ui.horizontal(|ui| {
            let (text, color, path) = match notice {
                Notice::Saved { path, text } => (text.as_str(), theme::TEXT, Some(path)),
                Notice::Warning { path, text } => (text.as_str(), theme::WARNING, Some(path)),
                Notice::Error { title, .. } => (*title, theme::WARNING, None),
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                close = widgets::icon_button(ui, Icon::Close, "Dismiss").clicked();
                if let Some(path) = path {
                    if ui.button("Show in folder").clicked() {
                        show_in_folder(path);
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(egui::Label::new(RichText::new(text).color(color)).truncate());
                });
            });
        });
        if let Notice::Error { text, .. } = notice {
            egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                let label = egui::Label::new(RichText::new(text).color(theme::MUTED).small());
                ui.add(label.selectable(true).wrap());
            });
        }
        if close {
            self.notice = None;
        }
    }
}

fn combo(ui: &mut Ui, id: &str, current: &str, contents: impl FnOnce(&mut Ui)) {
    ComboBox::from_id_salt(id).width(0.0).selected_text(current).show_ui(ui, contents);
}

/// Text that can be clicked.
fn link(ui: &mut Ui, text: &str, hint: &str) -> bool {
    ui.add(egui::Label::new(text).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(hint)
        .clicked()
}

fn show_in_folder(path: &Path) {
    // Explorer has its own quoting rules, so the argument is passed as is. Windows
    // file names can't contain quotes.
    let _ = std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn();
}

/// "1:05" or "1:05.250", with hours when needed.
fn clock(seconds: f64, millis: bool) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let (h, m, s) = (ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60);
    let mut text = if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") };
    if millis {
        text += &format!(".{:03}", ms % 1000);
    }
    text
}

fn bitrate(bps: f64) -> String {
    if bps >= 1e6 {
        format!("{:.1} Mbps", bps / 1e6)
    } else {
        format!("{:.0} kbps", bps / 1e3)
    }
}

#[cfg(test)]
impl App {
    pub fn is_ready(&self) -> bool {
        self.support.iter().all(Option::is_some) && self.loading.is_none()
    }
    pub fn range(&self) -> (f64, f64) {
        self.clip.as_ref().map_or((0.0, 0.0), |c| (c.start, c.end))
    }
    pub fn position(&self) -> f64 {
        self.clip.as_ref().map_or(0.0, |c| c.player.position())
    }
    pub fn is_playing(&self) -> bool {
        self.clip.as_ref().is_some_and(|c| c.player.is_playing())
    }
    pub fn is_exporting(&self) -> bool {
        self.job.is_some()
    }
    pub fn settings(&mut self) -> &mut Settings {
        &mut self.settings
    }
}
