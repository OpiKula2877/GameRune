//! The window: which page is open, the tabs above it, and the dialogs.

mod inside;
mod options;
mod start;

use std::sync::mpsc::Receiver;

use eframe::egui::{
    self, Color32, Context, CornerRadius, Frame, Id, Key, Margin, Modal, Panel, RichText, Ui,
    UserAttentionType, ViewportCommand, vec2,
};
use gamerune_audio::engine::{Devices, devices};
use gamerune_net::Phase;
use gamerune_proto::{
    PeerId,
    code::{CodeEntry, WordTable},
    msg::{RoomId, RoomMode},
};

use crate::{
    core::{Core, METER},
    keys::Key as TalkKey,
    text::Text,
    theme::*,
    widgets::{Kind, button, clip},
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
}

impl App {
    pub fn new(core: Core) -> Self {
        Self {
            core,
            page: Page::Start,
            entry: CodeEntry::new(WordTable::built_in()),
            name: String::new(),
            message: String::new(),
            hint: None,
            dialog: None,
            devices: Devices::default(),
            finding_devices: None,
            choosing_key: None,
            copied_at: f64::NEG_INFINITY,
            typing: false,
            focus_code: true,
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
        if let Some(text) = self.core.give_back.take() {
            if self.message.is_empty() {
                self.message = text;
            }
            self.hint = Some(self.text().not_sent);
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

    fn call_ended(&mut self) {
        self.message.clear();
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
        self.typing = false;
        if self.core.settings.name.is_empty() {
            self.first_start(ui);
        } else {
            self.top(ui);
            match self.page {
                Page::Start => self.start_page(ui),
                Page::Saved(host) => self.saved_page(ui, host),
                Page::Settings => self.settings_page(ui),
                Page::Call if self.core.call.is_some() => self.call_page(ui),
                Page::Call => self.open(Page::Start),
            }
            self.dialogs(ui.ctx());
        }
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

    fn top(&mut self, ui: &mut Ui) {
        let t = self.text();
        let frame = Frame::new().fill(BASALT).inner_margin(Margin {
            left: 20,
            right: 14,
            top: 8,
            bottom: 0,
        });
        Panel::top("tabs")
            .exact_size(50.0)
            .frame(frame)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(RichText::new("GameRune").font(bold(17.0)).color(CHALK));
                    ui.add_space(18.0);
                    let right = self.top_right_width(ui);
                    let mut left = ui.available_width() - right;

                    let mut go = None;
                    let start_width = tab_width(ui, t.join_or_host);
                    left -= start_width;
                    let mut offer = |ui: &mut Ui, page, title: &str| {
                        if left < 90.0 {
                            return;
                        }
                        let width = tab_width(ui, title).min(left).min(220.0);
                        left -= width + 4.0;
                        if tab(ui, title, width, self.page == page) {
                            go = Some(page);
                        }
                    };
                    let mut here = None;
                    if let Some(call) = &self.core.call {
                        here = call.state.as_ref().map(|s| s.host);
                        offer(ui, Page::Call, call.title());
                    }
                    for s in self.core.servers.iter().filter(|s| Some(s.host) != here) {
                        offer(ui, Page::Saved(s.host), &s.name);
                    }
                    if tab(ui, t.join_or_host, start_width, self.page == Page::Start) {
                        go = Some(Page::Start);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if tab(
                            ui,
                            t.settings,
                            tab_width(ui, t.settings),
                            self.page == Page::Settings,
                        ) {
                            go = Some(Page::Settings);
                        }
                        self.invite(ui);
                    });
                    if let Some(page) = go {
                        self.open(page);
                    }
                });
            });
    }

    fn top_right_width(&self, ui: &Ui) -> f32 {
        let code = self.core.call.as_ref().and_then(|c| c.code.as_ref());
        let invite = code.map_or(0.0, |c| 90.0 + 11.0 * c.to_string().len() as f32 + 40.0);
        tab_width(ui, self.text().settings) + invite
    }

    /// The code of the server we host, ready to be passed on.
    fn invite(&mut self, ui: &mut Ui) {
        let code = self.core.call.as_ref().and_then(|c| c.code.as_ref());
        let Some(code) = code.map(ToString::to_string) else {
            return;
        };
        let t = self.text();
        ui.add_space(6.0);
        let copied = ui.input(|i| i.time) - self.copied_at < 2.0;
        let label = if copied { t.copied } else { t.copy_code };
        if button(ui, label, Kind::Quiet).clicked() {
            self.copy(ui.ctx(), code.clone());
        }
        ui.label(RichText::new(code).font(mono(17.0)).color(CHALK));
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
        let frame = Frame::window(&ctx.style_of(egui::Theme::Dark)).inner_margin(24.0);
        let response = Modal::new(Id::unique("dialog"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(130))
            .show(ctx, |ui| {
                ui.set_width(400.0);
                match &mut dialog {
                    Dialog::Room {
                        id,
                        name,
                        mode,
                        fresh,
                    } => self.room_dialog(ui, *id, name, mode, fresh),
                    Dialog::CloseServer => self.close_dialog(ui),
                    Dialog::Help => self.help_dialog(ui),
                }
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

const TAB_PAD: f32 = 16.0;

fn tab_width(ui: &Ui, text: &str) -> f32 {
    clip(ui, text, bold(15.0), CHALK, 1000.0).size().x + 2.0 * TAB_PAD + 1.0
}

/// Tabs stand on the page they open, like cards.
fn tab(ui: &mut Ui, text: &str, width: f32, open: bool) -> bool {
    let size = vec2(width, 42.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, open, text));
    let lit = response.hovered() || response.has_focus();
    let color = if open || lit { CHALK } else { LICHEN };
    let font = if open { bold(15.0) } else { body(15.0) };
    let galley = clip(ui, text, font, color, width - 2.0 * TAB_PAD);
    let top = CornerRadius {
        nw: 8,
        ne: 8,
        sw: 0,
        se: 0,
    };
    let painter = ui.painter();
    if open {
        painter.rect_filled(rect, top, SLATE);
    }
    if response.has_focus() {
        let stroke = egui::Stroke::new(2.0, AMBER);
        painter.rect_stroke(rect.shrink(1.0), top, stroke, egui::StrokeKind::Inside);
    }
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
}

/// A strip above the page that says what is wrong and what helps.
fn strip(ui: &mut Ui, text: &str, action: Option<&str>) -> bool {
    Frame::new()
        .fill(SLATE)
        .corner_radius(8)
        .inner_margin(Margin::symmetric(14, 8))
        .show(ui, |ui| {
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
