//! The settings page.

use eframe::egui::{
    CentralPanel, ComboBox, CursorIcon, Frame, Margin, Rect, RichText, Role, ScrollArea, Sense,
    Stroke, Ui, WidgetInfo, vec2,
};
use gamerune_audio::engine::DeviceInfo;

use gamerune_proto::say::Badge;

use super::{
    App,
    frame::{BAR, heading},
    note, small,
    start::{LEFT, section},
    strip, title,
};
use crate::{
    carve::{self, SIGNS, STONES, plate},
    scene::{self, SCENES},
    text::Lang,
    theme::*,
    voice::TalkMode,
    widgets::{Kind, button, caret, field, focus_ring},
};

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut Ui) {
        let t = self.text();
        let look = self.core.look();
        self.head(ui, look, BAR + 86.0, |_, ui, land| {
            heading(ui, land, LEFT, t.settings, None);
        });
        CentralPanel::default()
            .frame(Frame::new().fill(FLOOR))
            .show(ui, |ui| {
                ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    Frame::new()
                        .inner_margin(Margin {
                            left: LEFT as i8,
                            right: 40,
                            top: 6,
                            bottom: 48,
                        })
                        .show(ui, |ui| self.settings(ui));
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

        ui.spacing_mut().item_spacing.x = 44.0;
        ui.columns(2, |sides| {
            for side in sides.iter_mut() {
                side.spacing_mut().item_spacing.x = 8.0;
                side.set_max_width(440.0);
            }
            self.about_you(&mut sides[0]);
            self.about_sound(&mut sides[1]);
        });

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

    fn about_you(&mut self, ui: &mut Ui) {
        let t = self.text();
        title(ui, t.you);
        // Not empty, because that would start the first start again.
        let mut name = self.core.settings.name.clone();
        let response = field(ui, t.name, &mut name, "", WELL);
        self.typing |= response.has_focus();
        if let Some(name) = gamerune_proto::msg::clean_name(&name).filter(|_| response.changed()) {
            self.core.settings.name = name;
        }
        small(ui, t.next_time);
        ui.add_space(8.0);
        self.badge(ui);

        section(ui, t.your_server);
        let hint = (t.default_server)(&self.core.settings.name);
        let server = &mut self.core.settings.server;
        self.typing |= field(ui, t.server_name, server, &hint, WELL).has_focus();
        ui.add_space(8.0);
        self.scenery(ui);

        self.friends(ui);
    }

    fn about_sound(&mut self, ui: &mut Ui) {
        let t = self.text();
        title(ui, t.when_to_talk);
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

        section(ui, t.language);
        ui.horizontal(|ui| {
            let lang = &mut self.core.settings.lang;
            ui.radio_value(lang, Lang::En, "English");
            ui.add_space(12.0);
            ui.radio_value(lang, Lang::Cs, "Čeština");
        });
    }

    /// The sign others know you by, and its stone.
    fn badge(&mut self, ui: &mut Ui) {
        let t = self.text();
        let now = self.core.badge();
        let (sign, stone) = (carve::sign_of(now), carve::stone_of(now));
        let badge = |sign: usize, stone: usize| Badge {
            sign: sign as u8,
            color: stone as u8,
        };
        small(ui, t.your_sign);
        let mut new = None;
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing = vec2(9.0, 9.0);
            ui.set_max_width(6.0 * 53.0);
            ui.horizontal_wrapped(|ui| {
                for (n, name) in t.signs.iter().enumerate().take(SIGNS) {
                    let b = badge(n, stone);
                    if choice(ui, name, vec2(44.0, 44.0), n == sign, |ui, rect| {
                        carve::stone(ui.painter(), b, rect, None);
                    }) {
                        new = Some(b);
                    }
                }
            });
            ui.add_space(2.0);
            ui.set_max_width(400.0);
            ui.horizontal(|ui| {
                for (n, name) in t.stones.iter().enumerate().take(STONES) {
                    let b = badge(sign, n);
                    if choice(ui, name, vec2(31.0, 31.0), n == stone, |ui, rect| {
                        let color = carve::stone_color(b);
                        ui.painter().add(plate(rect, 7.0, color, Stroke::NONE));
                    }) {
                        new = Some(b);
                    }
                }
            });
        });
        if let Some(badge) = new {
            self.core.wear(badge);
        }
    }

    fn scenery(&mut self, ui: &mut Ui) {
        let t = self.text();
        small(ui, t.look);
        let now = usize::from(self.core.settings.look) % SCENES;
        let mut new = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 9.0;
            let width = ((ui.available_width() - 4.0 * 9.0) / SCENES as f32).min(80.0);
            for (n, name) in t.looks.iter().enumerate().take(SCENES) {
                if choice(ui, name, vec2(width, 50.0), n == now, |ui, rect| {
                    scene::paint(ui.painter(), rect, n as u8, FLOOR);
                }) {
                    new = Some(n as u8);
                }
            }
        });
        if let Some(look) = new {
            self.core.set_look(look);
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

/// One of several pictures to choose from.
fn choice(
    ui: &mut Ui,
    name: &str,
    size: eframe::egui::Vec2,
    chosen: bool,
    paint: impl FnOnce(&Ui, Rect),
) -> bool {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, name));
    paint(ui, rect);
    let edge = if response.has_focus() {
        Some(AMBER)
    } else if chosen {
        Some(CHALK)
    } else if response.hovered() {
        Some(EDGE)
    } else {
        None
    };
    if let Some(color) = edge {
        focus_ring(ui.painter(), rect, 8.0, color);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
        .clicked()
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
