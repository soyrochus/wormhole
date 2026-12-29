use eframe::egui::{self, Color32, RichText, TextEdit, ViewportCommand};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};
use wormhole_rs::{
    Decision, Interaction, Options, Question, derive_output,
    providers::{Settings, classify},
    translate,
};

const ACCENT: Color32 = Color32::from_rgb(0, 100, 104);
const INK: Color32 = Color32::from_rgb(24, 44, 55);
const MUTED: Color32 = Color32::from_rgb(76, 98, 111);
pub fn launch(options: Options) -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    anyhow::ensure!(
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some(),
        "No graphical display. Launch --gui in a desktop session or use the CLI."
    );
    let native = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("org.soyrochus.WormholeRust")
            .with_inner_size([790., 740.])
            .with_min_inner_size([640., 510.]),
        ..Default::default()
    };
    eframe::run_native(
        "Wormhole Rust",
        native,
        Box::new(move |cc| {
            cc.egui_ctx.set_theme(egui::Theme::Light);
            cc.egui_ctx.global_style_mut(|s| {
                s.spacing.item_spacing = egui::vec2(10., 7.);
                s.spacing.button_padding = egui::vec2(12., 7.);
                s.spacing.interact_size.y = 30.;
                s.visuals.override_text_color = Some(INK);
                s.visuals.panel_fill = Color32::from_rgb(244, 247, 249);
                s.visuals.extreme_bg_color = Color32::from_rgb(241, 245, 248);
                s.visuals.widgets.inactive.bg_stroke =
                    egui::Stroke::new(1., Color32::from_rgb(186, 201, 211));
                s.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(231, 239, 243);
                s.visuals.widgets.inactive.bg_fill = Color32::from_rgb(229, 237, 240);
                s.visuals.selection.bg_fill = ACCENT;
            });
            Ok(Box::new(Desktop::new(options)))
        }),
    )
    .map_err(|e| anyhow::anyhow!("Could not launch the desktop: {e}"))
}

enum Event {
    Message(String),
    Progress(usize, usize),
    Ask(Question, String, mpsc::Sender<Decision>),
    Done(bool, String),
}
struct Worker {
    tx: mpsc::Sender<Event>,
    stop: Arc<AtomicBool>,
    ctx: egui::Context,
}
impl Worker {
    fn send(&self, event: Event) {
        let _ = self.tx.send(event);
        self.ctx.request_repaint();
    }
}
impl Interaction for Worker {
    fn info(&self, msg: &str) {
        self.send(Event::Message(msg.to_owned()))
    }
    fn warn(&self, msg: &str) {
        self.info(msg)
    }
    fn progress(&self, done: usize, total: usize) {
        self.send(Event::Progress(done, total))
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }
    fn decide(&self, kind: Question, msg: &str) -> Decision {
        let (tx, rx) = mpsc::channel();
        self.send(Event::Ask(kind, msg.into(), tx));
        while !self.cancelled() {
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(choice) => return choice,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                _ => {}
            }
        }
        Decision::Abort
    }
}

struct Desktop {
    opts: Options,
    input: String,
    output: String,
    source: String,
    target: String,
    model: String,
    provider: String,
    extra: String,
    worker: Option<mpsc::Receiver<Event>>,
    stop: Arc<AtomicBool>,
    log: Vec<String>,
    progress: (usize, usize),
    prompt: Option<(Question, String, mpsc::Sender<Decision>)>,
    result: Option<(bool, String)>,
    confirm_close: bool,
    closing: bool,
}
fn nonempty(s: &str) -> Option<String> {
    (!s.trim().is_empty()).then(|| s.trim().to_owned())
}
fn label(ui: &mut egui::Ui, name: &str) -> egui::Response {
    ui.label(RichText::new(name).color(MUTED).strong().size(13.))
}
fn field(ui: &mut egui::Ui, name: &str, text: &mut String, hint: &str) {
    let title = label(ui, name);
    ui.add_sized(
        [ui.available_width(), 32.],
        TextEdit::singleline(text)
            .margin(egui::vec2(8., 7.))
            .hint_text(hint),
    )
    .labelled_by(title.id);
}
fn card(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(Color32::WHITE)
        .inner_margin(16)
        .corner_radius(10)
        .stroke(egui::Stroke::new(1., Color32::from_rgb(217, 226, 231)))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui)
        });
}
fn path_row(ui: &mut egui::Ui, name: &str, path: &mut String, hint: &str, save: bool) {
    let title = label(ui, name);
    ui.horizontal(|ui| {
        ui.add_sized(
            [ui.available_width() - 112., 32.],
            TextEdit::singleline(path)
                .margin(egui::vec2(8., 7.))
                .hint_text(hint),
        )
        .labelled_by(title.id);
        if ui
            .add_sized(
                [102., 32.],
                egui::Button::new(if save { "Save as…" } else { "Browse…" }),
            )
            .clicked()
        {
            let mut dialog =
                rfd::FileDialog::new().add_filter("Office documents", &["docx", "pptx", "xlsx"]);
            if save && !hint.is_empty() {
                dialog = dialog.set_file_name(hint)
            }
            let choice = if save {
                dialog.save_file()
            } else {
                dialog.pick_file()
            };
            if let Some(file) = choice {
                *path = file.to_string_lossy().into_owned();
            }
        }
    });
}

impl Desktop {
    fn new(mut opts: Options) -> Self {
        let settings = Settings::load().unwrap_or_default();
        let provider = opts
            .provider
            .take()
            .map(|s| classify(&s).unwrap_or(&s).to_string())
            .unwrap_or_else(|| settings.default_provider().into());
        opts.debug_provider |= settings.debug();
        Self {
            input: opts
                .input_file
                .take()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            output: opts
                .output
                .take()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
            source: opts.source_language.take().unwrap_or_default(),
            target: opts.target_language.take().unwrap_or_default(),
            model: opts.model.take().unwrap_or_default(),
            extra: opts.instructions.take().unwrap_or_default(),
            provider,
            opts,
            worker: None,
            stop: Arc::default(),
            progress: (0, 0),
            log: vec![],
            prompt: None,
            result: None,
            confirm_close: false,
            closing: false,
        }
    }
    fn start(&mut self, ctx: &egui::Context) {
        if self.worker.is_some() {
            return;
        }
        let mut opts = self.opts.clone();
        opts.input_file = nonempty(&self.input).map(PathBuf::from);
        opts.output = nonempty(&self.output).map(PathBuf::from);
        opts.source_language = nonempty(&self.source);
        opts.target_language = nonempty(&self.target);
        opts.instructions = nonempty(&self.extra);
        opts.provider = nonempty(&self.provider);
        opts.model = nonempty(&self.model);
        self.log = vec!["Checking document…".into()];
        self.progress = (0, 0);
        self.stop = Arc::default();
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        let io = Worker {
            tx,
            stop: self.stop.clone(),
            ctx: ctx.clone(),
        };
        std::thread::spawn(move || match translate(&opts, &io) {
            Ok(summary) => io.send(Event::Done(true, summary.to_string())),
            Err(e) => io.send(Event::Done(false, format!("{e:#}"))),
        });
    }
    fn cancel(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.prompt = None;
    }
    fn poll(&mut self, ctx: &egui::Context) {
        while let Some(rx) = &self.worker {
            match rx.try_recv() {
                Ok(Event::Progress(a, b)) => self.progress = (a, b),
                Ok(Event::Message(msg)) => self.log.push(msg),
                Ok(Event::Ask(q, msg, tx)) => self.prompt = Some((q, msg, tx)),
                Err(mpsc::TryRecvError::Empty) => break,
                end => {
                    let (ok, msg) = match end {
                        Ok(Event::Done(ok, msg)) => (ok, msg),
                        _ => (false, "Translation worker stopped.".into()),
                    };
                    self.worker = None;
                    self.prompt = None;
                    self.confirm_close = false;
                    self.log.push(msg.clone());
                    self.result = Some((ok, msg));
                    if self.closing {
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                    }
                }
            }
        }
    }
    fn form(&mut self, ui: &mut egui::Ui) {
        card(ui, |ui| {
            path_row(
                ui,
                "Source document",
                &mut self.input,
                "Choose a .docx, .pptx or .xlsx file",
                false,
            );
            let name = if self.input.is_empty() || self.target.trim().is_empty() {
                String::new()
            } else {
                derive_output(std::path::Path::new(&self.input), &self.target)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            };
            path_row(
                ui,
                "Output document",
                &mut self.output,
                if name.is_empty() {
                    "Save beside the source with a language suffix"
                } else {
                    &name
                },
                true,
            );
        });
        card(ui, |ui| {
            ui.columns(2, |cols| {
                field(&mut cols[0], "From", &mut self.source, "Detect language");
                field(
                    &mut cols[1],
                    "Translate to",
                    &mut self.target,
                    "Language name or code",
                );
            });
            ui.columns(2, |cols| {
                let title = label(&mut cols[0], "Provider");
                let width = cols[0].available_width();
                egui::ComboBox::from_id_salt("provider")
                    .width(width)
                    .selected_text(&self.provider)
                    .show_ui(&mut cols[0], |ui| {
                        for name in [
                            "openai",
                            "legacy-openai",
                            "claude-code",
                            "codex",
                            "copilot",
                            "echo",
                        ] {
                            ui.selectable_value(&mut self.provider, name.into(), name);
                        }
                    })
                    .response
                    .labelled_by(title.id);
                field(
                    &mut cols[1],
                    "Model or deployment",
                    &mut self.model,
                    "Use provider default",
                );
            });
            let title = label(ui, "Custom instructions");
            ui.add_sized(
                [ui.available_width(), 58.],
                TextEdit::multiline(&mut self.extra)
                    .hint_text("Optional terminology, tone or style guidance")
                    .lock_focus(false),
            )
            .labelled_by(title.id);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.opts.force, "Overwrite output");
                ui.checkbox(&mut self.opts.non_interactive, "Non-interactive");
                ui.checkbox(&mut self.opts.verbose, "Verbose");
                ui.label("Batch size");
                ui.add(egui::DragValue::new(&mut self.opts.batch_guidance).range(1..=usize::MAX));
            });
            if self.provider == "echo" {
                ui.colored_label(ACCENT, "Offline check. Echo returns the original text.");
            }
            if self.opts.debug_provider {
                ui.colored_label(
                    Color32::DARK_RED,
                    "Provider debugging is on. The log may contain document text.",
                );
            }
        });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.confirm_close {
            egui::Modal::new("close".into()).show(ctx, |ui| {
                ui.heading("Stop the translation and close?");
                ui.label("Pending work will be discarded. Sent requests may still be billed.");
                ui.horizontal(|ui| {
                    if ui.button("Keep working").clicked() {
                        self.confirm_close = false;
                    }
                    if ui.button("Stop and close").clicked() {
                        self.closing = true;
                        self.confirm_close = false;
                        self.cancel();
                    }
                });
            });
        } else if let Some((q, msg, tx)) = &self.prompt {
            let mut answer = None;
            egui::Modal::new("decision".into()).show(ctx, |ui| {
                ui.set_width(460.);
                ui.heading(if *q == Question::Preflight {
                    "Review workbook"
                } else {
                    "Translation needs attention"
                });
                ui.label(msg);
                for line in self.log.iter().rev().take(3) {
                    ui.label(line);
                }
                ui.horizontal(|ui| {
                    if ui.button("Continue").clicked() {
                        answer = Some(Decision::Continue)
                    }
                    if *q == Question::RepeatedErrors && ui.button("Retry").clicked() {
                        answer = Some(Decision::Retry)
                    }
                    if ui.button("Abort").clicked() {
                        answer = Some(Decision::Abort)
                    }
                });
            });
            if let Some(answer) = answer {
                let _ = tx.send(answer);
                self.prompt = None;
            }
        } else if let Some((ok, msg)) = &self.result {
            let mut dismiss = false;
            egui::Modal::new("result".into()).show(ctx, |ui| {
                ui.set_width(490.);
                ui.heading(if *ok {
                    "Translation report"
                } else {
                    "Translation stopped"
                });
                egui::ScrollArea::vertical()
                    .max_height(340.)
                    .show(ui, |ui| {
                        ui.label(msg);
                    });
                dismiss = ui.button("Close report").clicked();
            });
            if dismiss {
                self.result = None;
            }
        }
    }
}

impl eframe::App for Desktop {
    fn ui(&mut self, root: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        self.poll(&ctx);
        let busy = self.worker.is_some();
        if busy && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.confirm_close = !self.closing;
        }
        if busy {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgb(244, 247, 249))
                    .inner_margin(22),
            )
            .show(root, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Wormhole").size(26.).strong());
                        ui.label(RichText::new("Rust").color(ACCENT).size(26.));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            label(ui, "Word   /   PowerPoint   /   Excel");
                        });
                    });
                    ui.add_space(5.);
                    ui.add_enabled_ui(!busy, |ui| self.form(ui));
                    ui.horizontal(|ui| {
                        if busy {
                            let (n, total) = self.progress;
                            let bar = egui::ProgressBar::new(n as f32 / total.max(1) as f32)
                                .desired_width(ui.available_width() - 110.)
                                .fill(ACCENT)
                                .text(format!("{n} / {total} batches"));
                            ui.add(bar);
                            if ui.button("Cancel").clicked() {
                                self.cancel();
                            }
                        } else {
                            let ready =
                                !self.input.trim().is_empty() && !self.target.trim().is_empty();
                            let button = egui::Button::new(
                                RichText::new("Translate document")
                                    .strong()
                                    .color(Color32::WHITE),
                            )
                            .fill(ACCENT)
                            .min_size(egui::vec2(ui.available_width(), 40.));
                            if ui.add_enabled(ready, button).clicked() {
                                self.start(&ctx)
                            }
                        }
                    });
                    label(ui, "Activity");
                    card(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(ui.available_height().max(85.))
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                if self.log.is_empty() {
                                    ui.colored_label(
                                        MUTED,
                                        "Select a document and a target language to begin.",
                                    );
                                }
                                for line in &self.log {
                                    ui.label(line);
                                }
                            });
                    });
                });
            });
        self.dialogs(&ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{path::Path, time::Instant};
    fn wait(app: &mut Desktop, ctx: &egui::Context, pending_prompt: bool) {
        let start = Instant::now();
        loop {
            app.poll(ctx);
            if app.worker.is_none() || (pending_prompt && app.prompt.is_some()) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn prefilled_workbook_cancel_during_decision_then_restart() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = egui::Context::default();
        let mut opts = Options::new(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/book.xlsx"),
            "es",
        );
        let out = dir.path().join("translated.xlsx");
        opts.provider = Some("echo".into());
        opts.output = Some(out.clone());
        opts.instructions = Some("Preserve names".into());
        let mut app = Desktop::new(opts);
        assert_eq!(app.provider, "echo");
        assert_eq!(app.extra, "Preserve names");
        app.start(&ctx);
        wait(&mut app, &ctx, true);
        assert_eq!(app.prompt.as_ref().unwrap().0, Question::Preflight);
        app.cancel();
        wait(&mut app, &ctx, false);
        assert!(!app.result.take().unwrap().0 && !out.exists());
        app.start(&ctx);
        wait(&mut app, &ctx, true);
        app.prompt
            .take()
            .unwrap()
            .2
            .send(Decision::Continue)
            .unwrap();
        wait(&mut app, &ctx, false);
        let (ok, text) = app.result.take().unwrap();
        assert!(ok && text.contains("Protected locations: 3") && out.exists());
        app.start(&ctx);
        wait(&mut app, &ctx, false);
        assert!(!app.result.take().unwrap().0);
    }
}
