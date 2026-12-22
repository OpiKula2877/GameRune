//! Join or host, the first start, and saved servers.

use chrono::{DateTime, Local, Utc};
use eframe::egui::{CentralPanel, Color32, Frame, Key, Margin, Panel, RichText, ScrollArea, Ui};
use gamerune_net::{End, HostCode, store::SavedServer};
use gamerune_proto::{
    PeerId,
    msg::{Refusal, clean_name},
};

use super::{App, Page, note, pressed_enter, small, strip, title};
use crate::{
    core::Ended,
    text::Text,
    theme::*,
    widgets::{Kind, button, button_if, code_field, field},
};

pub fn why_it_ended(ended: &Ended, t: &Text) -> Option<String> {
    let code = ended.code.as_ref().map(ToString::to_string);
    let code = code.as_deref().unwrap_or("?");
    Some(match ended.why {
        End::Left => return None,
        End::NotFound => (t.not_found)(code),
        End::CodeTaken => (t.code_taken)(code),
        End::Unreachable => t.unreachable.into(),
        End::Offline => t.offline.into(),
        End::Replaced => t.replaced.into(),
        End::Refused(why) => match why {
            Refusal::Declined => t.declined,
            Refusal::TryLater => t.try_later,
            Refusal::Full => t.full,
            Refusal::Version => t.version,
            Refusal::Removed => t.removed,
            Refusal::HostLeft => t.host_left,
        }
        .into(),
    })
}

fn last_joined(server: &SavedServer, t: &Text) -> String {
    let then = i64::try_from(server.last_seen_ms).unwrap_or(i64::MAX);
    let then = DateTime::<Utc>::from_timestamp_millis(then).unwrap_or_default();
    let days = Local::now().date_naive() - then.with_timezone(&Local).date_naive();
    (t.last_joined)(days.num_days())
}

impl App {
    pub(super) fn first_start(&mut self, ui: &mut Ui) {
        let t = self.text();
        CentralPanel::default()
            .frame(Frame::new().fill(FLOOR).inner_margin(Margin {
                left: 72,
                right: 72,
                top: 120,
                bottom: 20,
            }))
            .show(ui, |ui| {
                ui.set_max_width(440.0);
                ui.label(RichText::new(t.name_title).font(bold(28.0)).color(CHALK));
                note(ui, t.name_body);
                ui.add_space(14.0);
                let response = field(ui, t.name, &mut self.name, "", WELL);
                if self.focus_code {
                    response.request_focus();
                    self.focus_code = false;
                }
                ui.add_space(8.0);
                let name = clean_name(&self.name);
                let go = button_if(ui, name.is_some(), t.carry_on, Kind::Main).clicked()
                    || pressed_enter(ui, &response);
                if go && let Some(name) = name {
                    self.core.settings.name = name;
                    self.core.save_settings();
                    self.focus_code = true;
                }
            });
    }

    pub(super) fn start_page(&mut self, ui: &mut Ui) {
        let t = self.text();
        Panel::right("saved")
            .exact_size((ui.available_width() * 0.36).clamp(300.0, 430.0))
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(SLATE).inner_margin(Margin {
                left: 28,
                right: 24,
                top: 44,
                bottom: 20,
            }))
            .show(ui, |ui| self.saved_list(ui));

        CentralPanel::default()
            .frame(Frame::new().fill(FLOOR).inner_margin(Margin {
                left: 72,
                right: 32,
                top: 78,
                bottom: 20,
            }))
            .show(ui, |ui| {
                ui.label(RichText::new(t.start_title).font(bold(28.0)).color(CHALK));
                ui.scope(|ui| {
                    ui.set_max_width(430.0);
                    note(ui, t.start_body);
                });
                ui.add_space(18.0);
                let (response, entered) = code_field(ui, t.code_field, &mut self.entry);
                if std::mem::take(&mut self.focus_code) {
                    response.request_focus();
                }
                self.typing |= response.has_focus();
                ui.add_space(18.0);

                let code = self.entry.code();
                ui.horizontal_wrapped(|ui| {
                    let ready = code.is_some();
                    let join = button_if(ui, ready, t.join, Kind::Main).clicked() || entered;
                    let host = button_if(ui, ready, t.host_this, Kind::Plain).clicked();
                    let random = button(ui, t.host_random, Kind::Plain).clicked();
                    match code {
                        Some(code) if join => self.core.join_code(code),
                        Some(code) if host => self.core.host(HostCode::Own(code)),
                        _ if random => self.core.host(HostCode::Random),
                        _ => return,
                    }
                    self.entry.clear();
                    self.started();
                });
                ui.add_space(14.0);
                ui.scope(|ui| {
                    ui.set_max_width(480.0);
                    let ended = self.core.ended.as_ref();
                    if let Some(why) = ended.and_then(|e| why_it_ended(e, t)) {
                        strip(ui, &why, None);
                    } else if let Some(call) = &self.core.call {
                        note(ui, &(t.leaves)(call.title()));
                    }
                });
            });
    }

    /// Shows the call that was just started, or why it could not be.
    pub(super) fn started(&mut self) {
        self.message.clear();
        self.hint = None;
        let page = if self.core.call.is_some() {
            Page::Call
        } else {
            Page::Start
        };
        self.open(page);
    }

    fn saved_list(&mut self, ui: &mut Ui) {
        let t = self.text();
        ui.label(RichText::new(t.saved).font(bold(17.0)).color(CHALK));
        ui.add_space(12.0);
        let here = self.core.call.as_ref().and_then(|c| c.state.as_ref());
        let here = here.map(|s| s.host);
        let list: Vec<_> = self
            .core
            .servers
            .iter()
            .filter(|s| Some(s.host) != here)
            .cloned()
            .collect();
        if list.is_empty() {
            note(ui, t.saved_empty);
            return;
        }
        let mut join = None;
        ScrollArea::vertical().show(ui, |ui| {
            for s in &list {
                ui.push_id(s.host, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(48.0);
                        let text_width = ui.available_width() - 90.0;
                        ui.vertical(|ui| {
                            ui.set_width(text_width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let name = RichText::new(&s.name).font(bold(TEXT)).color(CHALK);
                            ui.add(eframe::egui::Label::new(name).truncate());
                            small(ui, &last_joined(s, t));
                        });
                        let right = eframe::egui::Layout::right_to_left(eframe::egui::Align::TOP);
                        ui.with_layout(right, |ui| {
                            let answer = button(ui, t.join, Kind::Plain);
                            // Several buttons here say the same.
                            let label = format!("{} {}", t.join, s.name);
                            ui.ctx()
                                .accesskit_node_builder(answer.id, |n| n.set_label(label));
                            if answer.clicked() {
                                join = Some(s.host);
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        });
        if let Some(host) = join {
            self.core.join_saved(host);
            self.started();
        }
    }

    pub(super) fn saved_page(&mut self, ui: &mut Ui, host: PeerId) {
        let t = self.text();
        let Some(server) = self.core.servers.iter().find(|s| s.host == host).cloned() else {
            self.open(Page::Start);
            return;
        };
        page_frame(ui, FLOOR, |ui| {
            ui.set_max_width(480.0);
            ui.label(RichText::new(&server.name).font(bold(28.0)).color(CHALK));
            note(ui, &last_joined(&server, t));
            if let Some(call) = &self.core.call {
                note(ui, &(t.leaves)(call.title()));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if button(ui, t.join, Kind::Main).clicked() {
                    self.core.join_saved(host);
                    self.started();
                }
                if button(ui, t.forget, Kind::Quiet).clicked() {
                    self.core.forget_server(host);
                    self.open(Page::Start);
                }
            });
        });
    }

    /// While looking, connecting or waiting at the door.
    pub(super) fn on_the_way(&mut self, ui: &mut Ui) {
        use gamerune_net::Phase;
        let t = self.text();
        let Some(call) = &self.core.call else { return };
        let (heading, text) = match (&call.phase, call.symbols) {
            (Phase::Waiting, Some(_)) => (t.waiting_title, Some(t.waiting_body)),
            (Phase::Searching, _) if call.hosting => (t.checking, None),
            (Phase::Searching, _) => (t.looking, None),
            _ => (t.connecting, None),
        };
        let symbols = call.symbols;
        let label = call.title().to_owned();
        let lang = self.core.settings.lang;
        page_frame(ui, FLOOR, |ui| {
            ui.set_max_width(520.0);
            ui.label(RichText::new(heading).font(bold(28.0)).color(CHALK));
            match text {
                Some(text) => note(ui, text),
                None => {
                    ui.label(RichText::new(label).font(mono(17.0)).color(LICHEN));
                }
            }
            ui.add_space(18.0);
            if let Some(symbols) = symbols {
                super::inside::symbols(ui, &symbols, lang, 104.0, 52.0, WELL);
                ui.add_space(18.0);
            }
            let cancel = button(ui, t.cancel, Kind::Plain).clicked();
            if cancel || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.core.leave();
                self.call_ended();
            }
        });
    }
}

pub(super) fn page_frame(ui: &mut Ui, fill: Color32, add: impl FnOnce(&mut Ui)) {
    CentralPanel::default()
        .frame(Frame::new().fill(fill).inner_margin(Margin {
            left: 72,
            right: 32,
            top: 78,
            bottom: 20,
        }))
        .show(ui, add);
}

pub(super) fn section(ui: &mut Ui, text: &str) {
    ui.add_space(22.0);
    title(ui, text);
    ui.add_space(2.0);
}
