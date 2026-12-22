//! The settings page.

use eframe::egui::{CentralPanel, ComboBox, Frame, Margin, RichText, ScrollArea, Ui, vec2};
use gamerune_audio::engine::DeviceInfo;

use super::{App, note, small, start::section, strip, title};
use crate::{
    text::Lang,
    theme::*,
    voice::TalkMode,
    widgets::{Kind, button, caret, field},
};

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        CentralPanel::default()
            .frame(Frame::new().fill(FLOOR))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin {
                            left: 72,
                            right: 32,
                            top: 40,
                            bottom: 48,
                        })
                        .show(ui, |ui| {
                            ui.set_max_width(520.0);
                            self.settings(ui);
                        });
                });
            });
    }

    fn settings(&mut self, ui: &mut Ui) {
        let t = self.text();
        ui.spacing_mut().interact_size.y = 28.0;
        let before = self.core.settings.clone();
        if self.core.not_saved && strip(ui, t.not_saved, Some(t.dismiss)) {
            self.core.not_saved = false;
        }

        title(ui, t.language);
        ui.horizontal(|ui| {
            let lang = &mut self.core.settings.lang;
            ui.radio_value(lang, Lang::En, "English");
            ui.add_space(12.0);
            ui.radio_value(lang, Lang::Cs, "Čeština");
        });

        section(ui, t.name);
        // Not empty, because that would start the first start again.
        let mut name = self.core.settings.name.clone();
        let response = field(ui, t.name, &mut name, "", WELL);
        self.typing |= response.has_focus();
        if let Some(name) = gamerune_proto::msg::clean_name(&name).filter(|_| response.changed()) {
            self.core.settings.name = name;
        }
        ui.add_space(6.0);
        let hint = (t.default_server)(&self.core.settings.name);
        small(ui, t.server_name);
        let server = &mut self.core.settings.server;
        self.typing |= field(ui, t.server_name, server, &hint, WELL).has_focus();
        small(ui, t.next_time);

        section(ui, t.when_to_talk);
        let mode = &mut self.core.settings.mode;
        ui.radio_value(mode, TalkMode::Hold, t.while_held);
        ui.radio_value(mode, TalkMode::Voice, t.when_i_speak);
        if self.core.settings.mode == TalkMode::Hold {
            self.talk_key(ui);
        }

        section(ui, t.microphone);
        let s = &mut self.core.settings;
        device(
            ui,
            t.microphone,
            &self.devices.inputs,
            &mut s.input,
            t.follow_windows,
        );
        ui.checkbox(&mut s.denoise, t.denoise);
        self.meter(ui);

        section(ui, t.speakers);
        let output = &mut self.core.settings.output;
        device(
            ui,
            t.speakers,
            &self.devices.outputs,
            output,
            t.follow_windows,
        );

        self.friends(ui);

        let now = &self.core.settings;
        if *now != before {
            if now.devices() != before.devices() {
                let choice = now.devices();
                self.core.voice.with(|e| e.choose(choice));
            }
            if now.denoise != before.denoise {
                let on = now.denoise;
                self.core.voice.with(|e| e.set_denoise(on));
            }
            // Written fields are saved when the page closes.
            if now.name == before.name && now.server == before.server {
                self.core.save_settings();
            }
        }
    }

    fn talk_key(&mut self, ui: &mut Ui) {
        let t = self.text();
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.label(RichText::new(t.talk_key).font(body(TEXT)).color(CHALK));
            ui.add_space(4.0);
            let choosing = self.choosing_key.is_some();
            let label = if choosing {
                t.press_a_key.to_owned()
            } else {
                self.core.settings.key.name()
            };
            if button(ui, &label, Kind::Plain).clicked() && !choosing {
                let (tx, rx) = std::sync::mpsc::channel();
                if let Some(keys) = self.core.keys() {
                    keys.choose(move |key| {
                        let _ = tx.send(key);
                    });
                    self.choosing_key = Some(rx);
                }
            }
        });
        small(ui, t.key_note);
    }

    /// Shows that the chosen microphone hears something.
    fn meter(&mut self, ui: &mut Ui) {
        let t = self.text();
        let Some((level, (works, _))) = self.core.voice.with(|e| (e.my_level(), e.working()))
        else {
            return;
        };
        if !works {
            strip(ui, t.no_mic, None);
            return;
        }
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 24.0), eframe::egui::Sense::hover());
            caret(ui.painter(), rect.left(), rect.center().y, level);
            small(ui, t.mic_test);
        });
    }

    fn friends(&mut self, ui: &mut Ui) {
        let t = self.text();
        section(ui, t.friends);
        if self.core.friends.is_empty() {
            note(ui, t.friends_empty);
            return;
        }
        note(ui, t.friends_note);
        let mut gone = None;
        for f in &self.core.friends {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&f.name).font(bold(TEXT)).color(CHALK));
                if button(ui, t.forget, Kind::Quiet).clicked() {
                    gone = Some(f.id);
                }
            });
        }
        if let Some(id) = gone {
            self.core.forget_friend(id);
        }
    }
}

fn device(
    ui: &mut Ui,
    label: &str,
    list: &[DeviceInfo],
    chosen: &mut Option<String>,
    default: &str,
) {
    let current = chosen
        .as_ref()
        .and_then(|id| list.iter().find(|d| d.id == *id))
        .map_or(default, |d| &d.name);
    let combo = ComboBox::from_id_salt(label)
        .width(ui.available_width().min(420.0))
        .selected_text(current)
        .truncate()
        .show_ui(ui, |ui| {
            ui.selectable_value(chosen, None, default);
            for d in list {
                ui.selectable_value(chosen, Some(d.id.clone()), &d.name);
            }
        });
    ui.ctx()
        .accesskit_node_builder(combo.response.id, |n| n.set_label(label));
}
