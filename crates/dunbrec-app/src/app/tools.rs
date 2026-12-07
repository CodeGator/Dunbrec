//! Offering to install the Arduino tools when a sketch cannot be built
//! without them, and carrying on with what was asked once they are there.

use super::*;
use crate::dialog::{Dialog, Kind, detail_box, paragraph};
use dunbrec_mcu::arduino::setup::{self, COMMANDS, Plan, Step};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};

/// Installs what is missing, as [`setup::install`] does.
type Install = fn(&AtomicBool, &dyn Fn(Step)) -> Result<(), String>;

/// How the tools are installed; tests put their own in place.
pub(super) struct Installer {
    pub plan: fn() -> Plan,
    pub install: Install,
}

impl Default for Installer {
    fn default() -> Self {
        // Tests never install anything on the computer they run on.
        #[cfg(test)]
        let install = |_: &AtomicBool, _: &dyn Fn(Step)| Err("Not in a test.".to_string());
        #[cfg(not(test))]
        let install = |cancel: &AtomicBool, step: &dyn Fn(Step)| setup::install(cancel, step);
        Self {
            plan: setup::plan,
            install,
        }
    }
}

/// What was being done when the tools were found to be missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Then {
    Run { paused: bool },
    Build { name: String },
}

/// What the installing thread says.
enum News {
    Doing(Step),
    Done(Result<(), String>),
}

enum State {
    Asking,
    Installing {
        step: Option<Step>,
        news: Receiver<News>,
        cancel: Arc<AtomicBool>,
    },
    Failed(String),
}

pub(super) struct ToolsWindow {
    plan: Plan,
    then: Then,
    state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Install,
    Copy,
    Close,
}

impl ToolsWindow {
    /// Take what the installing thread has said. True once all is installed.
    fn poll(&mut self) -> bool {
        let State::Installing { step, news, .. } = &mut self.state else {
            return false;
        };
        loop {
            match news.try_recv() {
                Ok(News::Doing(now)) => *step = Some(now),
                Ok(News::Done(Ok(()))) => return true,
                Ok(News::Done(Err(why))) => {
                    self.state = State::Failed(why);
                    return false;
                }
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    self.state = State::Failed("The installation stopped unexpectedly.".into());
                    return false;
                }
            }
        }
    }

    fn show(&self, ctx: &egui::Context) -> Option<Answer> {
        let by_hand = self.plan == Plan::ByHand;
        match &self.state {
            State::Asking => {
                let (buttons, answers): (&[&str], &[Answer]) = if by_hand {
                    (&["Copy commands", "Close"], &[Answer::Copy, Answer::Close])
                } else {
                    (
                        &["Install", "Copy commands", "Cancel"],
                        &[Answer::Install, Answer::Copy, Answer::Close],
                    )
                };
                let pressed = Dialog {
                    id: "arduino_tools",
                    kind: Kind::Question,
                    title: "Arduino tools needed",
                    buttons,
                    default: 0,
                    cancel: Some(buttons.len() - 1),
                }
                .show(ctx, |ui| match self.plan {
                    Plan::ToolAndCore => {
                        paragraph(
                            ui,
                            "Sketches are built with the Arduino command-line tool, which is not \
                             installed on this computer.",
                        );
                        ui.add_space(8.0);
                        paragraph(
                            ui,
                            "Install downloads it with Windows' package manager (winget), then \
                             its support for Arduino boards, accepting their licence \
                             agreements. Windows may ask you to allow the change. It can take \
                             several minutes.",
                        );
                    }
                    Plan::Core => {
                        paragraph(
                            ui,
                            "The Arduino command-line tool is installed, but not its support for \
                             Arduino boards (arduino:avr).",
                        );
                        ui.add_space(8.0);
                        paragraph(ui, "Install downloads it. It can take several minutes.");
                    }
                    Plan::ByHand => {
                        paragraph(
                            ui,
                            "Sketches are built with the Arduino command-line tool, which is not \
                             installed, and Dunbrec cannot install it on this computer. Install \
                             it, then run these commands, or just the second:",
                        );
                        ui.add_space(8.0);
                        detail_box(ui, COMMANDS);
                    }
                });
                pressed.map(|i| answers[i])
            }
            State::Installing { step, .. } => {
                // No button is highlighted, so Enter does not stop it.
                let pressed = Dialog {
                    id: "arduino_tools",
                    kind: Kind::Info,
                    title: "Installing the Arduino tools",
                    buttons: &["Cancel"],
                    default: 1,
                    cancel: Some(0),
                }
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        paragraph(
                            ui,
                            match step {
                                None => "Starting…",
                                Some(Step::Tool) => "Installing the command-line tool…",
                                Some(Step::Core) => "Installing support for Arduino boards…",
                            },
                        );
                    });
                    ui.add_space(8.0);
                    paragraph(ui, "This can take several minutes.");
                });
                (pressed == Some(0)).then_some(Answer::Close)
            }
            State::Failed(why) => {
                let (what, printed) = why.split_once('\n').unwrap_or((why, ""));
                let answers = [Answer::Install, Answer::Copy, Answer::Close];
                Dialog {
                    id: "arduino_tools",
                    kind: Kind::Error,
                    title: "Could not install the Arduino tools",
                    buttons: &["Try again", "Copy commands", "Close"],
                    default: 0,
                    cancel: Some(2),
                }
                .show(ctx, |ui| {
                    paragraph(ui, what);
                    if !printed.is_empty() {
                        ui.add_space(8.0);
                        detail_box(ui, printed);
                    }
                    ui.add_space(8.0);
                    paragraph(
                        ui,
                        "You can also install them yourself with these commands:",
                    );
                    ui.add_space(8.0);
                    detail_box(ui, COMMANDS);
                })
                .map(|i| answers[i])
            }
        }
    }
}

impl DunbrecApp {
    /// Say that the tools are needed, and offer to install them.
    pub(super) fn offer_tools(&mut self, then: Then) {
        if matches!(then, Then::Run { .. }) {
            self.simulation =
                Simulation::failed("Not started: the Arduino tools are needed to build sketches.");
        }
        self.tools_window = Some(ToolsWindow {
            plan: (self.installer.plan)(),
            then,
            state: State::Asking,
        });
    }

    /// Make the offer after a build outside a run (a run makes its own, in
    /// `continue_run`), once nothing else is being asked.
    pub(super) fn offer_tools_for_a_build(&mut self) {
        if matches!(self.simulation, Simulation::Building { .. }) || self.asking() {
            return;
        }
        if let Some(name) = self.active_mut().code.take_tools_request() {
            self.offer_tools(Then::Build { name });
        }
    }

    pub(super) fn tools_dialog(&mut self, ctx: &egui::Context) {
        let Some(window) = &mut self.tools_window else {
            return;
        };
        if window.poll() {
            self.tools_installed(ctx);
            return;
        }
        if matches!(window.state, State::Installing { .. }) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        match window.show(ctx) {
            Some(Answer::Install) => self.install_tools(ctx),
            Some(Answer::Copy) => ctx.copy_text(COMMANDS.to_string()),
            Some(Answer::Close) => {
                self.stop_installing();
                self.tools_window = None;
            }
            None => {}
        }
    }

    fn install_tools(&mut self, ctx: &egui::Context) {
        let Some(window) = &mut self.tools_window else {
            return;
        };
        let (tx, news): (Sender<News>, _) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let (install, stop, ctx) = (self.installer.install, cancel.clone(), ctx.clone());
        std::thread::spawn(move || {
            let done = install(&stop, &|step| {
                let _ = tx.send(News::Doing(step));
                ctx.request_repaint();
            });
            let _ = tx.send(News::Done(done));
            ctx.request_repaint();
        });
        window.state = State::Installing {
            step: None,
            news,
            cancel,
        };
    }

    /// Tell an installation under way to stop.
    pub(super) fn stop_installing(&mut self) {
        if let Some(ToolsWindow {
            state: State::Installing { cancel, .. },
            ..
        }) = &self.tools_window
        {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Carry on with what was asked.
    fn tools_installed(&mut self, ctx: &egui::Context) {
        let Some(window) = self.tools_window.take() else {
            return;
        };
        for circuit in &mut self.circuits {
            circuit.code.forget_missing_tools();
        }
        match window.then {
            Then::Run { paused } => self.run_pressed(paused),
            Then::Build { name } => self.build_pressed(ctx, &name),
        }
        ctx.request_repaint();
    }
}
