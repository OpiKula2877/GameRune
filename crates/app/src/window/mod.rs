//! The window: which page is open, and the dialogs above it.

mod chat;
mod frame;
mod inside;
mod options;
mod start;

use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, Color32, Context, Frame, Id, Key, Margin, Modal, RichText, Ui, UserAttentionType,
    ViewportCommand,
};
use gamerune_audio::engine::{Devices, devices};
use gamerune_net::Phase;
use gamerune_proto::{
    PeerId,
    code::{CodeEntry, WordTable},
    msg::{RoomId, RoomMode},
    say::{Mark, Say},
};

use crate::{
    core::{Core, METER},
    keys::Key as TalkKey,
    text::Text,
    theme::*,
    widgets::{Kind, button, plated},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Join or host.
    Start,
    /// The server we are in, or on the way to.
    Call,
    /// A saved server we are not in.
    Saved(PeerId),
    Settings,
}

enum Dialog {
    /// `id` is empty for a new room.
    Room {
        id: Option<RoomId>,
        name: String,
        mode: RoomMode,
        fresh: bool,
    },
    Poll {
        question: String,
        options: Vec<String>,
        fresh: bool,
    },
    /// One picture, as large as the window allows.
    Picture(RoomId, Mark),
    CloseServer,
    Help,
}

pub struct App {
    pub core: Core,
    page: Page,
    entry: CodeEntry,
    /// The name being written on the first start.
    name: String,
    message: String,
    talk: chat::Talk,
    /// One line above the message field, until the next message.
    hint: Option<&'static str>,
    dialog: Option<Dialog>,
    devices: Devices,
    finding_devices: Option<Receiver<Devices>>,
    choosing_key: Option<Receiver<TalkKey>>,
    copied_at: f64,
    /// A text field had the focus in this frame.
    typing: bool,
    focus_code: bool,
    focus_message: bool,
    /// The same for the frame before.
    was_typing: bool,
}

impl App {
    pub fn new(core: Core) -> Self {
        Self {
            core,
            page: Page::Start,
            entry: CodeEntry::new(WordTable::built_in()),
            name: String::new(),
            message: String::new(),
            talk: chat::Talk::default(),
            hint: None,
            dialog: None,
            devices: Devices::default(),
            finding_devices: None,
            choosing_key: None,
            copied_at: f64::NEG_INFINITY,
            typing: false,
            focus_code: true,
            focus_message: false,
            was_typing: false,
        }
    }

    pub fn text(&self) -> &'static Text {
        self.core.settings.lang.text()
    }

    /// Runs even while the window is minimized.
    pub fn logic(&mut self, ctx: &Context) {
        let was_in_call = self.core.call.is_some();
        self.core.pump();
        if was_in_call && self.core.call.is_none() {
            self.call_ended();
        }
        if std::mem::take(&mut self.core.attention) {
            let kind = UserAttentionType::Informational;
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(kind));
        }
        if let Some(say) = self.core.give_back.take() {
            self.give_back(say);
        }
        if let Some(found) = self
            .finding_devices
            .as_ref()
            .and_then(|r| r.try_recv().ok())
        {
            self.devices = found;
            self.finding_devices = None;
        }
        if let Some(key) = self.choosing_key.as_ref().and_then(|r| r.try_recv().ok()) {
            // Escape means "never mind".
            if key != TalkKey::Board(0x1B) {
                self.core.settings.key = key;
                self.core.save_settings();
            }
            self.choosing_key = None;
        }
    }

    fn give_back(&mut self, say: Say) {
        // Reactions and votes are quicker to repeat than to explain.
        self.hint = Some(self.text().not_sent);
        match say {
            Say::Text { text, covered, .. } if self.message.is_empty() => {
                self.message = if covered {
                    format!("/hide {text}")
                } else {
                    text
                };
            }
            Say::Picture {
                jpeg,
                width,
                height,
            } => self.talk.attach(crate::picture::Ready {
                jpeg,
                width,
                height,
            }),
            _ => {}
        }
    }

    fn call_ended(&mut self) {
        self.message.clear();
        self.talk = chat::Talk::default();
        self.hint = None;
        self.dialog = None;
        if self.page == Page::Call {
            self.open(Page::Start);
        }
    }

    fn open(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        if self.page == Page::Settings {
            self.core.save_settings();
            self.stop_choosing_key();
            let inside = |c: &crate::call::Call| c.phase == Phase::Inside;
            if !self.core.call.as_ref().is_some_and(inside) {
                self.core.voice.switch_off();
            }
        }
        self.page = page;
        if page == Page::Settings {
            self.core.sound_on();
            self.find_devices();
        }
        self.focus_code = page == Page::Start;
    }

    fn find_devices(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        // Asking Windows takes a moment.
        std::thread::spawn(move || tx.send(devices()));
        self.finding_devices = Some(rx);
    }

    fn stop_choosing_key(&mut self) {
        if self.choosing_key.take().is_some()
            && let Some(keys) = self.core.keys()
        {
            keys.stop_choosing();
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.was_typing = std::mem::take(&mut self.typing);
        if self.core.settings.name.is_empty() {
            self.first_start(ui);
        } else {
            match self.page {
                Page::Start => self.start_page(ui),
                Page::Saved(host) => self.saved_page(ui, host),
                Page::Settings => self.settings_page(ui),
                Page::Call if self.core.call.is_some() => self.call_page(ui),
                Page::Call => self.open(Page::Start),
            }
            self.dialogs(ui.ctx());
        }
        frame::edges(ui);
        let typing = self.typing && ui.input(|i| i.focused);
        self.core.voice.change(|s| s.typing = typing);
        self.keep_meters_moving(ui.ctx());
    }

    fn keep_meters_moving(&self, ctx: &Context) {
        let voice = &self.core.voice;
        let moving = self.page == Page::Settings
            || self.finding_devices.is_some()
            || self.choosing_key.is_some()
            || voice.my_level() > 0.0
            || voice.levels().iter().any(|(_, l)| *l > 0.01);
        if moving {
            ctx.request_repaint_after(METER);
        }
    }

    fn copy(&mut self, ctx: &Context, code: String) {
        ctx.copy_text(code);
        self.copied_at = ctx.input(|i| i.time);
        ctx.request_repaint_after_secs(2.1);
    }

    fn dialogs(&mut self, ctx: &Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let response = Modal::new(Id::unique("dialog"))
            .frame(Frame::NONE)
            .backdrop_color(Color32::from_black_alpha(130))
            .show(ctx, |ui| {
                plated(ui, SLATE, Margin::same(24), |ui| {
                    if !matches!(dialog, Dialog::Picture(..)) {
                        ui.set_width(400.0);
                    }
                    match &mut dialog {
                        Dialog::Room {
                            id,
                            name,
                            mode,
                            fresh,
                        } => self.room_dialog(ui, *id, name, mode, fresh),
                        Dialog::Poll {
                            question,
                            options,
                            fresh,
                        } => self.poll_dialog(ui, question, options, fresh),
                        Dialog::Picture(room, mark) => self.picture_dialog(ui, *room, *mark),
                        Dialog::CloseServer => self.close_dialog(ui),
                        Dialog::Help => self.help_dialog(ui),
                    }
                })
                .inner
            });
        if !response.inner && !response.should_close() {
            self.dialog = Some(dialog);
        }
    }

    fn close_dialog(&mut self, ui: &mut Ui) -> bool {
        let t = self.text();
        title(ui, t.close_title);
        note(ui, t.close_body);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if button(ui, t.close_server, Kind::Danger).clicked() {
                self.core.leave();
                self.call_ended();
                return true;
            }
            button(ui, t.stay, Kind::Plain).clicked()
        })
        .inner
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(bold(20.0)).color(CHALK));
}

fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(body(TEXT)).color(LICHEN));
}

fn small(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(body(SMALL)).color(LICHEN));
}

/// A strip above the page that says what is wrong and what helps.
fn strip(ui: &mut Ui, text: &str, action: Option<&str>) -> bool {
    plated(ui, SLATE, Margin::symmetric(14, 8), |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(text).font(body(14.5)).color(CHALK));
            action.is_some_and(|a| button(ui, a, Kind::Quiet).clicked())
        })
        .inner
    })
    .inner
}

fn pressed_enter(ui: &Ui, response: &egui::Response) -> bool {
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
