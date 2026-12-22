//! The server page: rooms with their people, the chat, and the voice dock.

use chrono::{DateTime, Local, Utc};
use eframe::egui::{
    self, Align, CentralPanel, Color32, CornerRadius, Frame, Key, Label, Layout, Margin, Panel,
    Popup, RichText, ScrollArea, Slider, Ui, vec2,
};
use gamerune_net::{Command, Phase};
use gamerune_proto::{
    PeerId,
    msg::{Knock, LOBBY, Peer, Room, RoomId, RoomMode, clean_name},
};

use super::{App, Dialog, note, pressed_enter, small, strip, title};
use crate::{
    slash::{self, Slash, Typed},
    symbols as pictures,
    text::{Lang, Text},
    theme::*,
    voice::TalkMode,
    widgets::{Kind, Row, button, button_if, clip, field, row},
};

/// Messages by one person this close together share one heading.
const TOGETHER_MS: u64 = 5 * 60 * 1000;

fn mode_name(mode: RoomMode, t: &Text) -> &'static str {
    match mode {
        RoomMode::Voice => t.voice,
        RoomMode::Silent => t.silent,
        RoomMode::Private => t.private,
    }
}

fn mode_note(mode: RoomMode, t: &Text) -> &'static str {
    match mode {
        RoomMode::Voice => t.voice_note,
        RoomMode::Silent => t.silent_note,
        RoomMode::Private => t.private_note,
    }
}

fn room_name<'a>(room: &'a Room, t: &Text) -> &'a str {
    if room.id == LOBBY {
        t.lobby
    } else {
        &room.name
    }
}

fn clock(at_ms: u64) -> String {
    let at = i64::try_from(at_ms).ok();
    let at = at.and_then(DateTime::<Utc>::from_timestamp_millis);
    at.map_or(String::new(), |at| {
        at.with_timezone(&Local).format("%H:%M").to_string()
    })
}

/// Four pictures with their words, so they can also be read out.
pub(super) fn symbols(
    ui: &mut Ui,
    four: &[u8; 4],
    lang: Lang,
    width: f32,
    size: f32,
    fill: Color32,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for number in four {
            let s = pictures::get(*number);
            let height = size + if size > 40.0 { 56.0 } else { 30.0 };
            let (rect, response) =
                ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
            let word = s.word(lang);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, word));
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(8), fill);
            let center = egui::Align2::CENTER_CENTER;
            let picture = rect.center() - vec2(0.0, height * 0.13);
            painter.text(picture, center, s.picture, body(size), CHALK);
            let font = body(if size > 40.0 { 16.0 } else { 12.5 });
            let word = clip(ui, word, font, CHALK, width - 4.0);
            let below = egui::pos2(rect.center().x, rect.bottom() - height * 0.17);
            painter.galley(below - word.size() / 2.0, word, CHALK);
        }
    });
}

impl App {
    pub(super) fn call_page(&mut self, ui: &mut Ui) {
        let Some(call) = &self.core.call else { return };
        if call.state.is_none() || !matches!(call.phase, Phase::Inside | Phase::Reconnecting) {
            self.on_the_way(ui);
            return;
        }
        self.dock(ui);
        self.rooms(ui);
        self.chat(ui);
    }

    // Rooms and people

    fn rooms(&mut self, ui: &mut Ui) {
        let t = self.text();
        Panel::left("rooms")
            .exact_size(290.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(SLATE).inner_margin(Margin {
                left: 10,
                right: 10,
                top: 12,
                bottom: 12,
            }))
            .show(ui, |ui| {
                Panel::bottom("new room")
                    .show_separator_line(false)
                    .frame(Frame::new().inner_margin(Margin {
                        left: 6,
                        top: 8,
                        ..Margin::ZERO
                    }))
                    .show(ui, |ui| {
                        if button(ui, t.new_room, Kind::Quiet).clicked() {
                            self.dialog = Some(Dialog::Room {
                                id: None,
                                name: String::new(),
                                mode: RoomMode::Voice,
                                fresh: true,
                            });
                        }
                    });
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let call = self.core.call.as_ref();
                    let Some(state) = call.and_then(|c| c.state.clone()) else {
                        return;
                    };
                    for room in &state.rooms {
                        ui.push_id(room.id, |ui| self.room(ui, room, &state.peers));
                        ui.add_space(6.0);
                    }
                });
            });
    }

    fn room(&mut self, ui: &mut Ui, room: &Room, peers: &[Peer]) {
        let t = self.text();
        let Some(call) = &self.core.call else { return };
        let (me, hosting) = (call.me, call.hosting);
        let here = room.members.contains(&me);
        let fill = if here { RAISED } else { Color32::TRANSPARENT };
        let knocks = if room.id == LOBBY {
            call.knocks.clone()
        } else {
            vec![]
        };
        Frame::new().fill(fill).corner_radius(8).show(ui, |ui| {
            let name = room_name(room, t);
            let note = match room.mode {
                RoomMode::Voice => "",
                _ if room.id == LOBBY => "",
                mode => mode_name(mode, t),
            };
            let header = Row {
                label: name,
                spoken: name,
                note,
                note_color: LICHEN,
                font: bold(16.0),
                color: CHALK,
                level: None,
                height: 40.0,
                selected: here,
                clickable: !here,
            };
            if row(ui, &header).clicked() {
                self.hint = None;
                self.core.go(room.id);
            }
            for knock in &knocks {
                self.knock(ui, knock);
            }
            for id in &room.members {
                if let Some(p) = peers.iter().find(|p| p.id == *id) {
                    self.person(ui, p, me, hosting);
                }
            }
            if !room.members.is_empty() || !knocks.is_empty() {
                ui.add_space(6.0);
            }
        });
    }

    fn level(&self, id: PeerId, me: PeerId) -> f32 {
        if id == me {
            return self.core.voice.my_level();
        }
        let levels = self.core.voice.levels();
        let found = levels.iter().find(|(who, _)| who == id.as_bytes());
        found.map_or(0.0, |(_, level)| *level)
    }

    fn person(&mut self, ui: &mut Ui, p: &Peer, me: PeerId, hosting: bool) {
        let t = self.text();
        let level = self.level(p.id, me);
        let state = if p.deafened {
            t.deafened
        } else if p.muted {
            t.muted
        } else {
            ""
        };
        let response = ui
            .push_id(p.id, |ui| {
                row(
                    ui,
                    &Row {
                        label: &p.name,
                        spoken: &p.name,
                        note: state,
                        note_color: CINNABAR_TEXT,
                        font: body(TEXT),
                        color: if level > 0.02 { CHALK } else { PAPER },
                        level: Some(level),
                        height: 32.0,
                        selected: false,
                        clickable: p.id != me,
                    },
                )
            })
            .inner;
        if p.id == me {
            return;
        }
        Popup::menu(&response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| {
                ui.set_width(230.0);
                ui.spacing_mut().item_spacing.y = 6.0;
                ui.label(RichText::new(&p.name).font(bold(TEXT)).color(CHALK));
                small(ui, t.volume);
                let mut percent = self.core.volume(p.id) * 100.0;
                let slider = Slider::new(&mut percent, 0.0..=200.0)
                    .step_by(5.0)
                    .suffix(" %");
                let slider = ui.add(slider);
                ui.ctx()
                    .accesskit_node_builder(slider.id, |n| n.set_label(t.volume));
                if slider.changed() {
                    self.core.set_volume(p.id, percent / 100.0);
                }
                if slider.drag_stopped() || slider.lost_focus() {
                    self.core.save_settings();
                }
                if hosting && button(ui, t.remove, Kind::Danger).clicked() {
                    self.core.forget_friend(p.id);
                    ui.close();
                }
            });
    }

    fn knock(&mut self, ui: &mut Ui, knock: &Knock) {
        let t = self.text();
        let lang = self.core.settings.lang;
        Frame::new()
            .fill(BASALT)
            .corner_radius(8)
            .outer_margin(Margin::symmetric(6, 4))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let text = (t.wants_in)(&knock.name);
                ui.label(RichText::new(text).font(bold(TEXT)).color(CHALK));
                let width = (ui.available_width() - 18.0) / 4.0;
                symbols(ui, &knock.symbols, lang, width, 26.0, RAISED);
                small(ui, t.compare);
                ui.horizontal(|ui| {
                    if button(ui, t.let_in, Kind::Main).clicked() {
                        self.core.admit(knock.id);
                    }
                    if button(ui, t.decline, Kind::Plain).clicked() {
                        self.core.send(Command::Decline(knock.id));
                    }
                });
            });
    }

    // Chat

    fn chat(&mut self, ui: &mut Ui) {
        let t = self.text();
        CentralPanel::default()
            .frame(Frame::new().fill(FLOOR).inner_margin(Margin {
                left: 20,
                right: 20,
                top: 14,
                bottom: 16,
            }))
            .show(ui, |ui| {
                let Some(call) = &self.core.call else { return };
                let Some(room) = call.room().cloned() else {
                    return;
                };
                let (hosting, online) = (call.hosting, call.phase == Phase::Inside);
                self.chat_header(ui, &room, hosting);
                self.strips(ui);
                Panel::bottom("write")
                    .show_separator_line(false)
                    .frame(Frame::new().inner_margin(Margin {
                        top: 8,
                        ..Margin::ZERO
                    }))
                    .show(ui, |ui| self.write(ui, room_name(&room, t), online));
                self.lines(ui, room.id);
            });
    }

    fn chat_header(&mut self, ui: &mut Ui, room: &Room, hosting: bool) {
        let t = self.text();
        ui.horizontal(|ui| {
            ui.set_height(34.0);
            ui.add_space(8.0);
            let name = clip(ui, room_name(room, t), bold(17.0), CHALK, 260.0);
            ui.label(name);
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if hosting && room.id != LOBBY && button(ui, t.edit_room, Kind::Quiet).clicked() {
                    self.dialog = Some(Dialog::Room {
                        id: Some(room.id),
                        name: room.name.clone(),
                        mode: room.mode,
                        fresh: true,
                    });
                }
                let text = match room.id {
                    LOBBY => t.lobby_note,
                    _ => mode_note(room.mode, t),
                };
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let text = RichText::new(text).font(body(14.0)).color(LICHEN);
                    ui.add(Label::new(text).truncate());
                });
            });
        });
    }

    fn strips(&mut self, ui: &mut Ui) {
        let t = self.text();
        let Some(call) = &self.core.call else { return };
        let lost = call.code_lost;
        let privacy = call.privacy_lost;
        if call.phase == Phase::Reconnecting {
            strip(ui, t.reconnecting, None);
        }
        if lost && strip(ui, t.code_lost, Some(t.new_code)) {
            self.core.send(Command::NewCode);
        }
        if privacy
            && strip(ui, t.privacy_lost, Some(t.dismiss))
            && let Some(call) = &mut self.core.call
        {
            call.privacy_lost = false;
        }
        let working = self
            .core
            .voice
            .with(gamerune_audio::engine::Engine::working);
        if let Some((microphone, speakers)) = working {
            if !microphone {
                strip(ui, t.no_mic, None);
            }
            if !speakers {
                strip(ui, t.no_speakers, None);
            }
        }
        if self.core.not_saved && strip(ui, t.not_saved, Some(t.dismiss)) {
            self.core.not_saved = false;
        }
    }

    fn lines(&self, ui: &mut Ui, room: RoomId) {
        let t = self.text();
        let Some(call) = &self.core.call else { return };
        let height = ui.available_height();
        let known = ui.scope_id().with(("chat height", room));
        ScrollArea::vertical()
            .id_salt(("chat", room))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                // Few messages stand at the bottom, next to where you write.
                let content = ui.data(|d| d.get_temp::<f32>(known)).unwrap_or(0.0);
                ui.add_space((height - content - 4.0).max(0.0));
                let top = ui.cursor().top();
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.spacing_mut().interact_size.y = 20.0;
                let mut last: Option<(PeerId, u64)> = None;
                for line in call.lines(room) {
                    let follows = last.is_some_and(|(from, at)| {
                        from == line.from && line.at_ms.saturating_sub(at) < TOGETHER_MS
                    });
                    if !follows {
                        if last.is_some() {
                            ui.add_space(12.0);
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            ui.label(RichText::new(&line.name).font(bold(TEXT)).color(CHALK));
                            small(ui, &clock(line.at_ms));
                        });
                    }
                    last = Some((line.from, line.at_ms));
                    ui.horizontal(|ui| {
                        ui.add_space(8.0);
                        let text = match &line.text {
                            Some(text) => RichText::new(text).color(PAPER),
                            None => RichText::new(t.unreadable).color(LICHEN),
                        };
                        ui.add(Label::new(text.font(body(TEXT))).wrap());
                    });
                }
                let now = ui.cursor().top() - top;
                if (now - content).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(known, now));
                    ui.ctx().request_repaint();
                }
            });
    }

    fn write(&mut self, ui: &mut Ui, room: &str, online: bool) {
        let t = self.text();
        ui.spacing_mut().item_spacing.y = 8.0;
        let offers: Vec<_> = slash::offer(&self.message).collect();
        if !offers.is_empty() {
            self.offers(ui, &offers);
        } else if let Some(hint) = self.hint {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                small(ui, hint);
            });
        }
        // Typing goes to the game or to push-to-talk until it is asked for.
        let wanted = !self.typing
            && self.dialog.is_none()
            && ui.memory(|m| m.focused().is_none())
            && ui.input(|i| {
                i.key_pressed(Key::Enter)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Text(s) if s == "/"))
            });
        let hint = (t.message_hint)(room);
        let write = |ui: &mut Ui| field(ui, t.message, &mut self.message, &hint, RAISED);
        let response = ui.add_enabled_ui(online, write).inner;
        if wanted {
            response.request_focus();
            if ui.input(|i| !i.key_pressed(Key::Enter)) {
                self.message = "/".into();
                put_cursor_at_end(ui, response.id, &self.message);
            }
        }
        self.typing |= response.has_focus();
        if response.changed() {
            self.hint = None;
        }
        if pressed_enter(ui, &response) {
            response.request_focus();
            self.enter(ui);
        }
    }

    fn offers(&self, ui: &mut Ui, offers: &[&slash::Spec]) {
        let t = self.text();
        Frame::new()
            .fill(SLATE)
            .corner_radius(8)
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                command_table(ui, offers, t);
            });
    }

    fn enter(&mut self, ui: &Ui) {
        let t = self.text();
        self.hint = None;
        let command = match slash::read(&self.message) {
            Typed::Nothing => return self.message.clear(),
            Typed::Text(text) => {
                self.message.clear();
                return self.core.say(text);
            }
            Typed::Incomplete => return self.hint = Some(t.needs_name),
            Typed::Unknown => return self.hint = Some(t.no_command),
            Typed::Command(command) => command,
        };
        match command {
            Slash::Help => self.dialog = Some(Dialog::Help),
            Slash::Mute => self.core.toggle_mute(),
            Slash::Deafen => self.core.toggle_deafen(),
            Slash::Join(name) => match self.core.room_named(&name) {
                Some(room) => self.core.go(room),
                None => return self.hint = Some(t.no_room),
            },
            Slash::New(name) => self.core.send(Command::CreateRoom {
                name,
                mode: RoomMode::Voice,
            }),
            Slash::Code => {
                let code = self.core.call.as_ref().and_then(|c| c.code.as_ref());
                if let Some(code) = code.map(ToString::to_string) {
                    self.copy(ui.ctx(), code);
                    self.hint = Some(t.copied);
                }
            }
            Slash::Leave => self.ask_to_leave(),
        }
        self.message.clear();
    }

    // Dock

    fn dock(&mut self, ui: &mut Ui) {
        let t = self.text();
        Panel::bottom("dock")
            .exact_size(64.0)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(BASALT)
                    .inner_margin(Margin::symmetric(20, 0)),
            )
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let s = self.core.voice.state();
                    let off = s.muted || s.deafened;
                    if button(ui, if off { t.unmute } else { t.mute }, Kind::Plain).clicked() {
                        self.core.toggle_mute();
                    }
                    let deafen = if s.deafened { t.undeafen } else { t.deafen };
                    if button(ui, deafen, Kind::Plain).clicked() {
                        self.core.toggle_deafen();
                    }
                    ui.add_space(8.0);
                    self.how_to_talk(ui, off, s.deafened);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let hosting = self.core.call.as_ref().is_some_and(|c| c.hosting);
                        let leave = if hosting { t.close_server } else { t.leave };
                        if button(ui, leave, Kind::Danger).clicked() {
                            self.ask_to_leave();
                        }
                        ui.add_space(6.0);
                        self.link(ui);
                    });
                });
            });
    }

    fn how_to_talk(&self, ui: &mut Ui, off: bool, deafened: bool) {
        let t = self.text();
        let has_voice = self.core.call.as_ref().is_some_and(|c| c.has_voice());
        let quiet = |text: &str| RichText::new(text).font(body(14.5)).color(LICHEN);
        if off {
            let text = if deafened { t.deafened } else { t.muted };
            ui.label(quiet(text).color(CINNABAR_TEXT));
        } else if !has_voice {
            // The page already says that there is no voice here.
        } else if self.core.settings.mode == TalkMode::Voice {
            ui.label(quiet(t.talks_by_voice));
        } else {
            ui.label(quiet(t.hold_to_talk));
            key_cap(ui, &self.core.settings.key.name());
        }
    }

    fn link(&self, ui: &mut Ui) {
        let t = self.text();
        let Some(call) = &self.core.call else { return };
        let text = match call.link {
            _ if call.hosting => t.you_host.into(),
            Some((true, ms)) => (t.direct)(ms),
            Some((false, ms)) => (t.relayed)(ms),
            None => return,
        };
        let text = RichText::new(text).font(body(14.5)).color(LICHEN);
        ui.add(Label::new(text).truncate());
    }

    fn ask_to_leave(&mut self) {
        let others = self
            .core
            .call
            .as_ref()
            .is_some_and(|c| c.hosting && c.state.as_ref().is_some_and(|s| s.peers.len() > 1));
        if others {
            self.dialog = Some(Dialog::CloseServer);
        } else {
            self.core.leave();
            self.call_ended();
        }
    }

    // Dialogs. Each returns true when it is done.

    pub(super) fn room_dialog(
        &mut self,
        ui: &mut Ui,
        id: Option<RoomId>,
        name: &mut String,
        mode: &mut RoomMode,
        fresh: &mut bool,
    ) -> bool {
        let t = self.text();
        title(
            ui,
            if id.is_some() {
                t.edit_room
            } else {
                t.new_room
            },
        );
        ui.add_space(4.0);
        let response = field(ui, t.room_name, name, t.room_name, WELL);
        if std::mem::take(fresh) {
            response.request_focus();
        }
        self.typing |= response.has_focus();
        ui.add_space(4.0);
        if id.is_some() && *mode == RoomMode::Private {
            note(ui, t.private_forever);
        } else {
            for option in [RoomMode::Voice, RoomMode::Silent, RoomMode::Private] {
                // A room people already used in the open cannot turn private.
                if id.is_some() && option == RoomMode::Private {
                    continue;
                }
                ui.scope(|ui| {
                    ui.spacing_mut().interact_size.y = 22.0;
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.radio_value(mode, option, mode_name(option, t));
                    ui.horizontal(|ui| {
                        ui.add_space(22.0);
                        ui.vertical(|ui| small(ui, mode_note(option, t)));
                    });
                });
            }
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let clean = clean_name(name);
            let done = if id.is_some() { t.save } else { t.create };
            let go = button_if(ui, clean.is_some(), done, Kind::Main).clicked()
                || pressed_enter(ui, &response);
            if go && let Some(name) = clean {
                let mode = *mode;
                self.core.send(match id {
                    Some(id) => Command::EditRoom { id, name, mode },
                    None => Command::CreateRoom { name, mode },
                });
                return true;
            }
            if button(ui, t.cancel, Kind::Plain).clicked() {
                return true;
            }
            if let Some(id) = id {
                let right = Layout::right_to_left(Align::Center);
                let delete = ui.with_layout(right, |ui| button(ui, t.delete_room, Kind::Danger));
                if delete.inner.clicked() {
                    self.core.send(Command::DeleteRoom(id));
                    return true;
                }
            }
            false
        })
        .inner
    }

    pub(super) fn help_dialog(&mut self, ui: &mut Ui) -> bool {
        let t = self.text();
        title(ui, t.slash_help);
        ui.add_space(4.0);
        command_table(ui, &slash::COMMANDS.iter().collect::<Vec<_>>(), t);
        ui.add_space(10.0);
        button(ui, t.dismiss, Kind::Plain).clicked()
    }
}

fn command_table(ui: &mut Ui, commands: &[&slash::Spec], t: &Text) {
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.spacing_mut().interact_size.y = 20.0;
    for c in commands {
        ui.horizontal(|ui| {
            let mut name = format!("/{}", c.name);
            if let Some(argument) = c.argument {
                name = format!("{name} <{}>", argument(t).to_lowercase());
            }
            let name = clip(ui, &name, mono(14.5), CHALK, 230.0);
            let used = name.size().x;
            ui.label(name);
            ui.add_space((210.0 - used).max(0.0));
            note(ui, (c.meaning)(t));
        });
    }
}

fn key_cap(ui: &mut Ui, name: &str) {
    let galley = clip(ui, name, mono(14.0), CHALK, 160.0);
    let size = vec2((galley.size().x + 16.0).max(26.0), 26.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, name));
    let stroke = egui::Stroke::new(1.0, LICHEN);
    ui.painter()
        .rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, CHALK);
}

fn put_cursor_at_end(ui: &Ui, id: egui::Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ui.ctx(), id);
}
