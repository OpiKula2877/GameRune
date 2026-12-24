//! The few widgets that egui does not have the way we want them.

use std::sync::Arc;

use eframe::egui::{
    Color32, CursorIcon, Event, EventFilter, FontId, Frame, Galley, InnerResponse, Key, Margin,
    Painter, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
    accesskit, pos2,
    text::{LayoutJob, TextWrapping},
    vec2,
};
use gamerune_proto::{code::CodeEntry, say::Badge};

use crate::{
    carve::{self, Icon, plate},
    theme::{self, *},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The one thing most people came to do.
    Main,
    Plain,
    /// Ends or removes something.
    Danger,
    /// Text only, for things on the side.
    Quiet,
    /// Text only, for the thing that needs an answer.
    Call,
}

/// One line of text that ends with an ellipsis where the space does.
pub fn clip(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap = TextWrapping::truncate_at_width(width.max(20.0));
    ui.painter().layout_job(job)
}

/// Around whatever the keyboard is on, or what is chosen.
pub fn focus_ring(painter: &Painter, rect: Rect, cut: f32, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let points = carve::hewn(rect.expand(3.0), cut + 1.5);
    painter.add(Shape::closed_line(points, stroke));
}

pub fn button(ui: &mut Ui, text: &str, kind: Kind) -> Response {
    button_with(ui, None, text, kind)
}

pub fn button_with(ui: &mut Ui, icon: Option<Icon>, text: &str, kind: Kind) -> Response {
    let quiet = matches!(kind, Kind::Quiet | Kind::Call);
    let (font, side, height) = if quiet {
        let font = if kind == Kind::Call {
            bold(14.5)
        } else {
            body(14.5)
        };
        (font, 6.0, 30.0)
    } else {
        (bold(15.0), 16.0, 36.0)
    };
    let text_color = match kind {
        Kind::Main => ON_AMBER,
        Kind::Plain => CHALK,
        Kind::Danger => ON_CINNABAR,
        Kind::Quiet => LICHEN,
        Kind::Call => AMBER,
    };
    let galley = clip(
        ui,
        text,
        font,
        Color32::PLACEHOLDER,
        ui.available_width().max(60.0) - 2.0 * side,
    );
    let lead = if icon.is_some() { 26.0 } else { 0.0 };
    let size = vec2(galley.size().x + 2.0 * side + lead, height);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let lit = enabled && (response.hovered() || response.has_focus());
        let fill = match kind {
            Kind::Main => AMBER,
            Kind::Danger => CINNABAR,
            Kind::Plain => RAISED,
            Kind::Quiet | Kind::Call => Color32::TRANSPARENT,
        };
        let (mut fill, mut color) = match (lit, quiet) {
            (true, true) => (RAISED, if kind == Kind::Call { AMBER } else { CHALK }),
            (true, false) if kind == Kind::Plain => (RAISED_MORE, text_color),
            (true, false) => (fill.lerp_to_gamma(CHALK, 0.15), text_color),
            _ => (fill, text_color),
        };
        if response.is_pointer_button_down_on() {
            fill = fill.lerp_to_gamma(BASALT, 0.2);
        }
        if !enabled {
            // Clearly waiting for something, but still readable.
            if !quiet {
                fill = RAISED.gamma_multiply(0.55);
            }
            color = LICHEN.gamma_multiply(0.75);
        }
        let painter = ui.painter();
        painter.add(plate(rect, CUT, fill, Stroke::NONE));
        if let Some(icon) = icon {
            let at = pos2(rect.left() + side + 8.0, rect.center().y);
            carve::icon(painter, icon, at, 19.0, color);
        }
        let at = rect.center() + vec2(lead, 0.0) / 2.0 - galley.size() / 2.0;
        painter.galley_with_override_text_color(at, galley, color);
        if response.has_focus() {
            focus_ring(painter, rect, CUT, AMBER);
        }
    }
    response.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn button_if(ui: &mut Ui, enabled: bool, text: &str, kind: Kind) -> Response {
    ui.add_enabled_ui(enabled, |ui| button(ui, text, kind))
        .inner
}

/// A square button with a picture. Its name shows when the pointer rests on it.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, side: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let lit = enabled && (response.hovered() || response.has_focus());
    let painter = ui.painter();
    if lit {
        painter.add(plate(rect, CUT, RAISED_MORE, Stroke::NONE));
    }
    let color = match (enabled, lit) {
        (false, _) => LICHEN.gamma_multiply(0.5),
        (true, true) if color == LICHEN => CHALK,
        _ => color,
    };
    carve::icon(painter, icon, rect.center(), (side * 0.6).round(), color);
    if response.has_focus() {
        focus_ring(painter, rect.shrink(2.0), CUT, AMBER);
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
}

/// The block caret of a terminal, which widens with the voice.
pub fn caret(painter: &Painter, x: f32, y: f32, level: f32) {
    let speaking = level > 0.02;
    let width = if speaking {
        // Quiet speech must be visible too.
        5.0 + 7.0 * level.clamp(0.0, 1.0).sqrt()
    } else {
        3.0
    };
    let color = if speaking {
        AMBER
    } else {
        LICHEN.gamma_multiply(0.45)
    };
    let rect = Rect::from_min_size(pos2(x, y - 8.0), vec2(width, 16.0));
    painter.rect_filled(rect, 0.0, color);
}

/// What stands in front of a row.
#[derive(Clone, Copy)]
pub enum Lead {
    Icon(Icon),
    /// A person, and how loud they are.
    Stone(Badge, f32),
}

/// A row that can be chosen, such as a room or a person.
pub struct Row<'a> {
    pub label: &'a str,
    pub lead: Lead,
    pub note: &'a str,
    /// Stands for the note where a picture says it better.
    pub signs: &'a [Icon],
    pub font: FontId,
    pub color: Color32,
    pub height: f32,
    pub selected: bool,
    pub clickable: bool,
}

pub fn row(ui: &mut Ui, r: &Row) -> Response {
    let sense = if r.clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), r.height), sense);
    let (role, enabled) = if r.clickable {
        (Role::Button, ui.is_enabled())
    } else {
        (Role::Label, true)
    };
    response.widget_info(|| WidgetInfo::selected(role, enabled, r.selected, r.label));
    if !r.note.is_empty() {
        ui.ctx()
            .accesskit_node_builder(response.id, |n| n.set_description(r.note));
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }
    let painter = ui.painter();
    if r.clickable && (response.hovered() || response.has_focus()) {
        painter.add(plate(rect, CUT, RAISED_MORE, Stroke::NONE));
    }
    if response.has_focus() {
        focus_ring(painter, rect.shrink(3.0), 3.0, AMBER);
    }
    let y = rect.center().y;
    let mut right = rect.right() - 10.0;
    if r.signs.is_empty() && !r.note.is_empty() {
        let note = clip(ui, r.note, body(SMALL), LICHEN, rect.width() * 0.5);
        right -= note.size().x;
        painter.galley(pos2(right, y - note.size().y / 2.0), note, LICHEN);
        right -= 10.0;
    }
    for sign in r.signs {
        carve::icon(painter, *sign, pos2(right - 8.0, y), 17.0, CINNABAR_TEXT);
        right -= 24.0;
    }
    let (x, voice) = match r.lead {
        Lead::Icon(icon) => {
            let at = pos2(rect.left() + 20.0, y);
            carve::icon(
                painter,
                icon,
                at,
                18.0,
                if r.selected { CHALK } else { LICHEN },
            );
            (rect.left() + 38.0, 0.0)
        }
        Lead::Stone(badge, level) => {
            let stone = Rect::from_center_size(pos2(rect.left() + 24.0, y), vec2(26.0, 26.0));
            let ring = (level > 0.02).then_some(AMBER);
            carve::stone(painter, badge, stone, ring);
            (rect.left() + 47.0, level)
        }
    };
    let label = clip(ui, r.label, r.font.clone(), r.color, right - x - 18.0);
    let end = x + label.size().x + 5.0;
    painter.galley(pos2(x, y - label.size().y / 2.0), label, r.color);
    // Behind the name, like the caret behind what was just typed.
    if voice > 0.02 {
        caret(painter, end, y, voice);
    }
    if r.clickable {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Puts a hewn plate under whatever `add` draws.
pub fn plated<R>(
    ui: &mut Ui,
    fill: Color32,
    margin: Margin,
    add: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let under = ui.painter().add(Shape::Noop);
    let inner = Frame::new().inner_margin(margin).show(ui, add);
    let shape = plate(inner.response.rect, 8.0, fill, Stroke::NONE);
    ui.painter().set(under, shape);
    inner
}

/// A single-line text field.
pub fn field(ui: &mut Ui, label: &str, text: &mut String, hint: &str, fill: Color32) -> Response {
    field_with(ui, label, text, hint, fill, 0)
}

/// Leaves some points on the right for buttons inside the field.
pub fn field_with(
    ui: &mut Ui,
    label: &str,
    text: &mut String,
    hint: &str,
    fill: Color32,
    right: i8,
) -> Response {
    let width = ui.available_width();
    let before = ui.painter().add(Shape::Noop);
    // Keeps the focus when something appears above the field.
    let id = ui.make_persistent_id(label);
    let edit = TextEdit::singleline(text)
        .id(id)
        .hint_text(eframe::egui::RichText::new(hint).color(LICHEN))
        .font(body(TEXT))
        .text_color(CHALK)
        .frame(Frame::NONE.inner_margin(Margin {
            left: 16,
            right: 12 + right,
            ..Margin::ZERO
        }))
        .align(eframe::egui::Align2::LEFT_CENTER)
        .min_size(vec2(0.0, 44.0))
        .desired_width(width);
    let response = ui.add(edit);
    let edge = if response.has_focus() {
        Stroke::new(2.0, AMBER)
    } else {
        Stroke::NONE
    };
    ui.painter()
        .set(before, plate(response.rect, 7.0, fill, edge));
    name_field(ui, &response, label);
    response
}

fn name_field(ui: &Ui, response: &Response, label: &str) {
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_label(label));
}

/// The two boxes of `XXX.XX`. They become one while a word is written.
pub fn code_field(ui: &mut Ui, label: &str, entry: &mut CodeEntry) -> (Response, bool) {
    const CELL: f32 = 46.0;
    const HEIGHT: f32 = 84.0;
    const PAD: f32 = 14.0;
    const GAP: f32 = 34.0;

    let id = ui.make_persistent_id("code field");
    let count = entry.text().chars().count();
    let done = entry.code().is_some();
    // One place more than what is written, so the length gives nothing away.
    let places = if done { count } else { count + 1 }.max(5);
    let full = 5.0 * CELL + 4.0 * PAD + GAP;
    let wide = (places as f32 * CELL + 2.0 * PAD).min(ui.available_width());
    let (rect, _) = ui.allocate_exact_size(vec2(full.max(wide), HEIGHT), Sense::hover());
    let response = ui.interact(rect, id, Sense::click());
    if response.clicked() {
        response.request_focus();
    }

    let mut entered = false;
    if response.has_focus() {
        let filter = EventFilter {
            escape: false,
            ..EventFilter::default()
        };
        ui.memory_mut(|m| m.set_focus_lock_filter(id, filter));
        for event in ui.input(|i| i.filtered_events(&filter)) {
            match event {
                Event::Text(text) => {
                    for key in text.chars() {
                        entry.press(key);
                    }
                }
                Event::Paste(text) => {
                    entry.paste(&text);
                }
                Event::Key {
                    key, pressed: true, ..
                } => match key {
                    Key::Backspace => entry.backspace(),
                    Key::Delete => entry.clear(),
                    Key::Enter => entered = true,
                    _ => {}
                },
                _ => {}
            }
        }
    }
    set_by_assistive_tool(ui, id, entry);

    let time = if ui.style().animation_time == 0.0 {
        0.0
    } else {
        0.32
    };
    let merge = ui.ctx().animate_bool_with_time_and_easing(
        id.with("merge"),
        entry.merged(),
        time,
        eframe::egui::emath::easing::cubic_in_out,
    );
    let text = entry.text().to_owned();
    response.widget_info(|| {
        let mut info = WidgetInfo::text_edit(true, &text, &text, "");
        info.label = Some(label.into());
        info
    });
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_label(label);
        node.add_action(accesskit::Action::SetValue);
    });

    if ui.is_rect_visible(rect) {
        let shape = CodeShape {
            merge,
            cell: CELL
                .min((rect.width() - 2.0 * PAD) / text.chars().count().max(places).max(1) as f32),
            focus: response.has_focus(),
        };
        shape.paint(ui.painter(), rect, &text, done, PAD, GAP, places);
    }
    (response.on_hover_cursor(CursorIcon::Text), entered)
}

/// Screen readers and voice control fill the field in as a whole.
fn set_by_assistive_tool(ui: &Ui, id: eframe::egui::Id, entry: &mut CodeEntry) {
    let value = ui.input(|i| {
        i.accesskit_action_requests(id, accesskit::Action::SetValue)
            .filter_map(|r| match &r.data {
                Some(accesskit::ActionData::Value(v)) => Some(v.to_string()),
                _ => None,
            })
            .last()
    });
    if let Some(value) = value
        && !entry.paste(&value)
    {
        entry.clear();
        for key in value.chars() {
            entry.press(key);
        }
    }
}

struct CodeShape {
    /// 0 for two boxes and a dot, 1 for one box.
    merge: f32,
    cell: f32,
    focus: bool,
}

impl CodeShape {
    #[allow(clippy::too_many_arguments)]
    fn paint(
        &self,
        painter: &Painter,
        rect: Rect,
        text: &str,
        done: bool,
        pad: f32,
        gap: f32,
        places: usize,
    ) {
        let apart = 1.0 - self.merge;
        let (cell, gap) = (self.cell, gap * apart);
        let inner = pad * apart;
        let a = Rect::from_min_size(rect.min, vec2(cell * 3.0 + pad + inner, rect.height()));
        let more = (places.max(5) - 3) as f32;
        let b = Rect::from_min_size(
            pos2(a.right() + gap, rect.top()),
            vec2(cell * more + pad + inner, rect.height()),
        );
        let edge = if self.focus {
            Stroke::new(2.0, AMBER)
        } else {
            Stroke::new(1.0, EDGE)
        };
        if self.merge > 0.98 {
            let whole = a.union(b);
            painter.add(plate(whole, 10.0, WELL, edge));
        } else {
            painter.add(plate(a, 10.0, WELL, edge));
            painter.add(plate(b, 10.0, WELL, edge));
            let dot = pos2(a.right() + gap / 2.0, rect.bottom() - 18.0);
            painter.circle_filled(dot, 5.0 * apart * apart, CHALK);
        }
        let place = |i: usize| {
            let x = if i < 3 {
                a.left() + pad + cell * (i as f32 + 0.5)
            } else {
                b.left() + inner + cell * (i as f32 - 2.5)
            };
            pos2(x, rect.center().y)
        };
        let font = theme::mono(54.0 * (cell / 46.0));
        let mut count = 0;
        for (i, c) in text.chars().enumerate() {
            let center = eframe::egui::Align2::CENTER_CENTER;
            painter.text(place(i), center, c, font.clone(), CHALK);
            count += 1;
        }
        if !done {
            let size = vec2(26.0, 48.0) * (cell / 46.0);
            let block = Rect::from_center_size(place(count), size);
            if self.focus {
                painter.rect_filled(block, 0.0, AMBER);
            } else {
                let stroke = Stroke::new(1.0, EDGE);
                painter.rect_stroke(block, 0.0, stroke, StrokeKind::Inside);
            }
        }
    }
}
