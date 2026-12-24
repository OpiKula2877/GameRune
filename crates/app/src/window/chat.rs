//! The chat of a room: what was said, and the field to say more.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
};

use chrono::{DateTime, Local, Utc};
use eframe::egui::{
    self, Align, Color32, ColorImage, Context, CursorIcon, Event, Key, Label, Layout, Margin, Rect,
    RichText, Role, ScrollArea, Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, UiBuilder,
    WidgetInfo, pos2, vec2,
};
use gamerune_net::Command;
use gamerune_proto::{
    PeerId,
    msg::{RoomId, RoomMode},
    say::{MAX_OPTIONS, Mark, Say},
};

use super::{App, Dialog, inside::command_table, note, pressed_enter, small, title};
use crate::{
    call::{Call, Gist, Line, Quote, What},
    carve::{self, Icon, plate},
    picture::{self, Ready},
    slash::{self, Slash, Typed},
    text::Text,
    theme::*,
    widgets::{Kind, button, button_if, button_with, clip, field, field_with, icon_button, plated},
    win,
};

/// Messages by one person this close together share one heading.
const TOGETHER_MS: u64 = 5 * 60 * 1000;
/// Longer lines are hard to read.
const WIDEST: f32 = 720.0;
/// Left of the text stands who said it.
const INDENT: f32 = 50.0;
/// Pictures ready to be shown. The rest is unpacked again when needed.
const MAX_SHOWN: usize = 24;

/// The reactions, in the order of [`Text::faces`].
const FACES: [Color32; gamerune_proto::say::FACES as usize] = [
    Color32::from_rgb(0x8F, 0xC1, 0xE8),
    Color32::from_rgb(0xEF, 0xD0, 0x7A),
    Color32::from_rgb(0xEE, 0x7B, 0x74),
    Color32::from_rgb(0xEE, 0x99, 0x5C),
    Color32::from_rgb(0xEF, 0xD0, 0x7A),
    Color32::from_rgb(0x8F, 0xC1, 0xE8),
    CHALK,
    Color32::from_rgb(0xBB, 0xA6, 0xEE),
];

/// What the chat remembers between two pictures of the window.
#[derive(Default)]
pub(super) struct Talk {
    reply: Option<(RoomId, Mark, Quote)>,
    /// The message chosen with the arrow keys.
    picked: Option<Mark>,
    just_picked: bool,
    /// The message whose reactions are being chosen.
    reacting: Option<Mark>,
    /// Hidden texts that were uncovered.
    uncovered: HashSet<Mark>,
    attached: Option<(Ready, Option<TextureHandle>)>,
    /// A picture that is being made ready to be sent.
    preparing: Option<Receiver<Option<Prepared>>>,
    album: Album,
}

enum Prepared {
    Ready(Ready),
    /// The file dialog was closed without a choice.
    Nothing,
}

impl Talk {
    pub(super) fn attach(&mut self, ready: Ready) {
        self.attached = Some((ready, None));
    }

    fn prepare(&mut self, ctx: &Context, make: impl FnOnce() -> Option<Prepared> + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(make());
            ctx.request_repaint();
        });
        self.preparing = Some(rx);
    }
}

#[derive(Default)]
struct Album {
    /// The last number says when it was last looked at.
    pictures: HashMap<(Mark, bool), (Unpacked, u64)>,
    clock: u64,
}

enum Unpacked {
    Working(Receiver<Option<ColorImage>>),
    Done(TextureHandle),
    Broken,
}

impl Album {
    /// `whole` is for the large view. In the chat fewer pixels do.
    fn get(
        &mut self,
        ctx: &Context,
        mark: Mark,
        jpeg: &Arc<[u8]>,
        whole: bool,
    ) -> Option<&TextureHandle> {
        self.clock += 1;
        let clock = self.clock;
        let entry = self.pictures.entry((mark, whole)).or_insert_with(|| {
            let (tx, rx) = channel();
            let (jpeg, ctx) = (jpeg.clone(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(picture::read(&jpeg, (!whole).then_some(840)));
                ctx.request_repaint();
            });
            (Unpacked::Working(rx), clock)
        });
        entry.1 = clock;
        if let Unpacked::Working(rx) = &entry.0
            && let Ok(done) = rx.try_recv()
        {
            entry.0 = done.map_or(Unpacked::Broken, |p| {
                Unpacked::Done(ctx.load_texture("picture", p, TextureOptions::LINEAR))
            });
        }
        if self.pictures.len() > MAX_SHOWN {
            let oldest = self.pictures.iter().min_by_key(|(_, (_, at))| *at);
            if let Some(key) = oldest.map(|(key, _)| *key) {
                self.pictures.remove(&key);
            }
        }
        match self.pictures.get(&(mark, whole)) {
            Some((Unpacked::Done(texture), _)) => Some(texture),
            _ => None,
        }
    }
}

/// What was clicked in the chat. Carried out after everything is drawn.
enum Act {
    React(Mark, u8),
    Vote(Mark, u8),
    Reply(Mark, Quote),
    Unsay(u64),
    Open(Mark),
}

fn clock(at_ms: u64) -> String {
    let at = i64::try_from(at_ms).ok();
    let at = at.and_then(DateTime::<Utc>::from_timestamp_millis);
    at.map_or(String::new(), |at| {
        at.with_timezone(&Local).format("%H:%M").to_string()
    })
}

fn gist<'a>(gist: &'a Gist, t: &'a Text) -> &'a str {
    match gist {
        Gist::Words(words) => words,
        Gist::Picture => t.picture,
        Gist::Covered => t.hidden,
    }
}

fn who(call: &Call, people: &[PeerId]) -> String {
    let state = call.state.as_ref();
    let names = people
        .iter()
        .filter_map(|id| Some(state?.peer(*id)?.name.as_str()));
    names.collect::<Vec<_>>().join(", ")
}

impl App {
    pub(super) fn lines(&mut self, ui: &mut Ui, room: RoomId) {
        // Taken out, so the messages can be read while it changes.
        let mut talk = std::mem::take(&mut self.talk);
        let act = self.draw_lines(ui, room, &mut talk);
        talk.just_picked = false;
        self.talk = talk;
        match act {
            None => {}
            Some(Act::React(mark, face)) => self.core.react(room, mark, face),
            Some(Act::Vote(mark, option)) => self.core.vote(room, mark, option),
            Some(Act::Unsay(n)) => self.core.say(Say::Unsay(n)),
            Some(Act::Open(mark)) => self.dialog = Some(Dialog::Picture(room, mark)),
            Some(Act::Reply(mark, quote)) => {
                self.talk.reply = Some((room, mark, quote));
                self.focus_message = true;
            }
        }
    }

    fn draw_lines(&self, ui: &mut Ui, room: RoomId, talk: &mut Talk) -> Option<Act> {
        let t = self.text();
        let call = self.core.call.as_ref()?;
        if call.lines(room).next().is_none() {
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| note(ui, t.chat_empty));
            return None;
        }
        let height = ui.available_height();
        let known = ui.scope_id().with(("chat height", room));
        let mut act = None;
        ScrollArea::vertical()
            .id_salt(("chat", room))
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                // Few messages stand at the bottom, next to where you write.
                let content = ui.data(|d| d.get_temp::<f32>(known)).unwrap_or(0.0);
                ui.add_space((height - content - 4.0).max(0.0));
                let top = ui.cursor().top();
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.spacing_mut().interact_size.y = 20.0;
                let mut last: Option<(PeerId, u64)> = None;
                for line in call.lines(room) {
                    let follows = last.is_some_and(|(from, at)| {
                        from == line.from && line.at_ms.saturating_sub(at) < TOGETHER_MS
                    });
                    if last.is_some() && !follows {
                        ui.add_space(10.0);
                    }
                    last = Some((line.from, line.at_ms));
                    let id = (line.from, line.n, line.at_ms);
                    let new = ui.push_id(id, |ui| draw_line(ui, call, line, follows, talk, t));
                    act = act.take().or(new.inner);
                }
                let now = ui.cursor().top() - top;
                if (now - content).abs() > 0.5 {
                    ui.data_mut(|d| d.insert_temp(known, now));
                    ui.ctx().request_repaint();
                }
            });
        act
    }

    // Writing

    pub(super) fn write(&mut self, ui: &mut Ui, room: RoomId, name: &str, online: bool) {
        let t = self.text();
        ui.spacing_mut().item_spacing.y = 8.0;
        self.take_pictures(ui);
        self.pick(ui, room);
        let offers: Vec<_> = slash::offer(&self.message).collect();
        if !offers.is_empty() {
            plated(ui, SLATE, Margin::symmetric(16, 10), |ui| {
                ui.set_width(ui.available_width());
                command_table(ui, &offers, t);
            });
        } else if let Some(hint) = self.hint {
            small(ui, hint);
        } else if self.talk.picked.is_some() {
            small(ui, t.pick_help);
        }
        self.attached(ui);
        self.replying(ui, room);

        // Typing goes to the game or to push-to-talk until it is asked for.
        let wanted = !self.typing
            && self.dialog.is_none()
            && ui.memory(|m| m.focused().is_none())
            && ui.input(|i| {
                i.key_pressed(Key::Enter)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, Event::Text(s) if s == "/"))
            });
        let hint = (t.message_hint)(name);
        let write = |ui: &mut Ui| field_with(ui, t.message, &mut self.message, &hint, RAISED, 112);
        let response = ui.add_enabled_ui(online, write).inner;
        let tools = response.rect.with_min_x(response.rect.right() - 120.0);
        self.tools(ui, tools, online);
        if wanted {
            response.request_focus();
            if ui.input(|i| !i.key_pressed(Key::Enter)) {
                self.message = "/".into();
                put_cursor_at_end(ui, response.id, &self.message);
            }
        }
        if std::mem::take(&mut self.focus_message) {
            response.request_focus();
        }
        self.typing |= response.has_focus();
        if response.changed() {
            self.hint = None;
            self.talk.picked = None;
        }
        if pressed_enter(ui, &response) {
            response.request_focus();
            self.enter(ui, room);
        }
    }

    /// The buttons at the end of the message field.
    fn tools(&mut self, ui: &mut Ui, rect: Rect, online: bool) {
        let t = self.text();
        let layout = Layout::left_to_right(Align::Center);
        ui.scope_builder(UiBuilder::new().max_rect(rect).layout(layout), |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if !online {
                ui.disable();
            }
            if icon_button(ui, Icon::Picture, t.add_picture, 34.0, LICHEN).clicked() {
                let (owner, kind) = (win::front_window(), t.picture);
                self.talk
                    .prepare(ui.ctx(), move || match win::choose_picture(owner, kind) {
                        Some(path) => picture::from_file(&path).map(Prepared::Ready),
                        None => Some(Prepared::Nothing),
                    });
            }
            if icon_button(ui, Icon::Poll, t.add_poll, 34.0, LICHEN).clicked() {
                self.start_poll();
            }
            if icon_button(ui, Icon::Dice, t.roll, 34.0, LICHEN).clicked() {
                self.core.roll(6);
            }
        });
    }

    fn start_poll(&mut self) {
        self.dialog = Some(Dialog::Poll {
            question: String::new(),
            options: vec![String::new(); 2],
            fresh: true,
        });
    }

    /// Pictures that were pasted or dropped on the window.
    fn take_pictures(&mut self, ui: &Ui) {
        let ctx = ui.ctx();
        if self.dialog.is_none() {
            let pasted = ui.input(|i| {
                i.events.iter().find_map(|e| match e {
                    Event::PasteImage(picture) => Some(picture.clone()),
                    _ => None,
                })
            });
            if let Some(picture) = pasted {
                let make = move || picture::from_clipboard(&picture).map(Prepared::Ready);
                self.talk.prepare(ctx, make);
            }
            let dropped = ui.input(|i| i.raw.dropped_files.first().map(|f| f.path().to_owned()));
            if let Some(path) = dropped {
                let make = move || picture::from_file(&path).map(Prepared::Ready);
                self.talk.prepare(ctx, make);
            }
        }
        let Some(done) = self.talk.preparing.as_ref().map(Receiver::try_recv) else {
            return;
        };
        match done {
            Ok(Some(Prepared::Ready(ready))) => {
                self.talk.attach(ready);
                self.hint = None;
                self.focus_message = true;
            }
            Ok(Some(Prepared::Nothing)) => {}
            Ok(None) => self.hint = Some(self.text().bad_picture),
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
        }
        self.talk.preparing = None;
    }

    fn attached(&mut self, ui: &mut Ui) {
        let t = self.text();
        let Some((ready, texture)) = &mut self.talk.attached else {
            return;
        };
        if texture.is_none() {
            let small = picture::read(&ready.jpeg, Some(240));
            *texture = small.map(|p| ui.ctx().load_texture("attached", p, TextureOptions::LINEAR));
        }
        let texture = texture.as_ref();
        let drop = plated(ui, SLATE, Margin::same(10), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if let Some(texture) = texture {
                    let size = texture.resolution_vec2();
                    let size = size * (64.0 / size.y).min(140.0 / size.x);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    paint_picture(ui, texture, rect);
                }
                ui.add_space(6.0);
                note(ui, t.picture_ready);
                close_at_end(ui, t.cancel)
            })
            .inner
        });
        if drop.inner || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.talk.attached = None;
        }
    }

    fn replying(&mut self, ui: &mut Ui, room: RoomId) {
        let t = self.text();
        // Another room does not know that message.
        self.talk.reply.take_if(|(r, _, _)| *r != room);
        let Some((_, _, quote)) = &self.talk.reply else {
            return;
        };
        let drop = plated(ui, SLATE, Margin::symmetric(14, 6), |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let color = carve::name_color(quote.badge);
                let label = (t.replying)(&quote.name);
                ui.label(RichText::new(label).font(bold(14.0)).color(color));
                let width = ui.available_width() - 44.0;
                ui.label(clip(ui, gist(&quote.gist, t), body(14.0), LICHEN, width));
                close_at_end(ui, t.cancel)
            })
            .inner
        });
        if drop.inner || ui.input(|i| i.key_pressed(Key::Escape)) {
            self.talk.reply = None;
        }
    }

    /// Up and Down choose a message from the empty field.
    fn pick(&mut self, ui: &Ui, room: RoomId) {
        let Some(call) = &self.core.call else { return };
        if !self.message.is_empty() || !self.was_typing || self.dialog.is_some() {
            self.talk.picked = None;
            return;
        }
        let marks: Vec<_> = call
            .lines(room)
            .filter(|l| l.what != What::Unreadable)
            .map(Line::mark)
            .collect();
        let at = self
            .talk
            .picked
            .and_then(|m| marks.iter().position(|x| *x == m));
        let (up, down, escape) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.key_pressed(Key::Escape),
            )
        });
        let next = match at {
            _ if escape => None,
            None if up => marks.len().checked_sub(1),
            Some(at) if up => Some(at.saturating_sub(1)),
            Some(at) if down => (at + 1 < marks.len()).then_some(at + 1),
            at => at,
        };
        self.talk.picked = next.map(|n| marks[n]);
        self.talk.just_picked = up || down;
        let Some(mark) = self.talk.picked else { return };
        let mut face = None;
        ui.input_mut(|i| {
            i.events.retain(|e| match e {
                Event::Text(s) => match s.parse::<usize>() {
                    Ok(n) if (1..=FACES.len()).contains(&n) => {
                        face = Some(n - 1);
                        false
                    }
                    _ => true,
                },
                _ => true,
            });
        });
        if let Some(face) = face {
            self.core.react(room, mark, face as u8);
        }
        if mark.from == call.me && ui.input(|i| i.key_pressed(Key::Delete)) {
            self.core.say(Say::Unsay(mark.n));
            self.talk.picked = None;
        }
    }

    fn enter(&mut self, ui: &Ui, room: RoomId) {
        let t = self.text();
        self.hint = None;
        if let Some((ready, _)) = self.talk.attached.take() {
            self.core.say(Say::Picture {
                jpeg: ready.jpeg,
                width: ready.width,
                height: ready.height,
            });
        }
        if self.message.is_empty()
            && let Some(mark) = self.talk.picked.take()
            && let Some(line) = self.core.call.as_ref().and_then(|c| c.line(room, mark))
        {
            self.talk.reply = Some((room, mark, line.quote()));
            return;
        }
        let command = match slash::read(&self.message) {
            Typed::Nothing => return self.message.clear(),
            Typed::Text(text) => return self.send_text(text, false),
            Typed::Incomplete => return self.hint = Some(t.needs_name),
            Typed::Unknown => return self.hint = Some(t.no_command),
            Typed::Command(command) => command,
        };
        match command {
            Slash::Hide(text) => return self.send_text(text, true),
            Slash::Roll(sides) => self.core.roll(sides),
            Slash::Poll => self.start_poll(),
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

    fn send_text(&mut self, text: String, covered: bool) {
        self.message.clear();
        let reply = self.talk.reply.take().map(|(_, mark, _)| mark);
        self.core.say(Say::Text {
            text,
            reply,
            covered,
        });
    }

    // Dialogs. Each returns true when it is done.

    pub(super) fn poll_dialog(
        &mut self,
        ui: &mut Ui,
        question: &mut String,
        options: &mut Vec<String>,
        fresh: &mut bool,
    ) -> bool {
        let t = self.text();
        title(ui, t.poll_title);
        ui.add_space(4.0);
        let response = field(ui, t.question, question, t.question, WELL);
        if std::mem::take(fresh) {
            response.request_focus();
        }
        self.typing |= response.has_focus();
        ui.add_space(6.0);
        for (n, option) in options.iter_mut().enumerate() {
            let label = (t.answer)(n + 1);
            self.typing |= field(ui, &label, option, &label, WELL).has_focus();
        }
        if options.len() < MAX_OPTIONS
            && button_with(ui, Some(Icon::Plus), t.add_option, Kind::Quiet).clicked()
        {
            options.push(String::new());
        }
        ui.add_space(10.0);
        let poll = Say::Poll {
            question: question.trim().into(),
            options: options
                .iter()
                .map(|o| o.trim().to_owned())
                .filter(|o| !o.is_empty())
                .collect(),
        };
        ui.horizontal(|ui| {
            if button_if(ui, poll.is_fine(), t.ask, Kind::Main).clicked() {
                self.core.say(poll);
                return true;
            }
            button(ui, t.cancel, Kind::Plain).clicked()
        })
        .inner
    }

    pub(super) fn picture_dialog(&mut self, ui: &mut Ui, room: RoomId, mark: Mark) -> bool {
        let t = self.text();
        let line = self.core.call.as_ref().and_then(|c| c.line(room, mark));
        let Some(What::Picture {
            jpeg,
            width,
            height,
        }) = line.map(|l| &l.what)
        else {
            return true;
        };
        let size = vec2(f32::from(*width), f32::from(*height));
        let space = ui.ctx().content_rect().size() - vec2(120.0, 180.0);
        let size = size * (space.x / size.x).min(space.y / size.y).min(1.0);
        ui.set_width(size.x.max(260.0));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        match self.talk.album.get(ui.ctx(), mark, jpeg, true) {
            Some(texture) => paint_picture(ui, texture, rect),
            None => _ = ui.painter().add(plate(rect, 8.0, WELL, Stroke::NONE)),
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if button_with(ui, Some(Icon::Copy), t.copy_picture, Kind::Plain).clicked()
                && let Some(picture) = picture::read(jpeg, None)
            {
                ui.ctx().copy_image(picture);
            }
            button(ui, t.dismiss, Kind::Plain).clicked()
        })
        .inner
    }
}

fn close_at_end(ui: &mut Ui, label: &str) -> bool {
    let layout = Layout::right_to_left(Align::Center);
    ui.with_layout(layout, |ui| {
        icon_button(ui, Icon::Close, label, 28.0, LICHEN).clicked()
    })
    .inner
}

/// A picture with its corners struck off, like everything else.
fn paint_picture(ui: &Ui, texture: &TextureHandle, rect: Rect) {
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for p in carve::hewn(rect, 7.0) {
        mesh.vertices.push(egui::epaint::Vertex {
            pos: p,
            uv: ((p - rect.min) / rect.size()).to_pos2(),
            color: Color32::WHITE,
        });
    }
    for n in 1..7 {
        mesh.add_triangle(0, n, n + 1);
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn draw_line(
    ui: &mut Ui,
    call: &Call,
    line: &Line,
    follows: bool,
    talk: &mut Talk,
    t: &Text,
) -> Option<Act> {
    let mark = line.mark();
    let mut act = None;
    let under = ui.painter().add(Shape::Noop);
    let from = ui.cursor().min;
    let width = ui.available_width();
    ui.add_space(3.0);
    if !follows {
        let stone = Rect::from_min_size(from + vec2(4.0, 5.0), vec2(34.0, 34.0));
        carve::stone(ui.painter(), line.badge, stone, None);
        ui.horizontal(|ui| {
            ui.add_space(INDENT);
            let color = carve::name_color(line.badge);
            ui.label(RichText::new(&line.name).font(bold(TEXT)).color(color));
            small(ui, &clock(line.at_ms));
        });
    }
    ui.horizontal(|ui| {
        ui.add_space(INDENT);
        ui.vertical(|ui| {
            ui.set_max_width((width - INDENT - 12.0).min(WIDEST));
            ui.spacing_mut().item_spacing.y = 4.0;
            act = draw_what(ui, call, line, talk, t);
            if !line.faces.is_empty() {
                ui.add_space(1.0);
                if let Some(face) = draw_faces(ui, call, line, t) {
                    act = Some(Act::React(mark, face));
                }
            }
        });
    });
    ui.add_space(3.0);
    let row = Rect::from_min_max(from, pos2(from.x + width, ui.cursor().top()));
    if line.what == What::Unreadable {
        return act;
    }
    let picked = talk.picked == Some(mark);
    if picked && talk.just_picked {
        ui.scroll_to_rect(row.expand(6.0), None);
    }
    if !picked && !ui.rect_contains_pointer(row) {
        talk.reacting.take_if(|m| *m == mark);
        return act;
    }
    let shape = plate(row, CUT, SLATE.gamma_multiply(0.7), Stroke::NONE);
    ui.painter().set(under, shape);
    act.or(toolbar(ui, call, line, row, talk, t))
}

/// What can be done with a message, at its upper right.
fn toolbar(
    ui: &mut Ui,
    call: &Call,
    line: &Line,
    row: Rect,
    talk: &mut Talk,
    t: &Text,
) -> Option<Act> {
    const SIDE: f32 = 28.0;
    let mark = line.mark();
    let choosing = talk.reacting == Some(mark);
    let mine = line.from == call.me;
    let count = if choosing {
        FACES.len()
    } else {
        2 + usize::from(mine)
    };
    let size = vec2(count as f32 * SIDE + 8.0, SIDE + 4.0);
    let corner = pos2(row.right() - size.x - 6.0, row.top() - 5.0);
    let clip = ui.clip_rect();
    let corner = pos2(corner.x, corner.y.max(clip.top() + 1.0));
    let rect = Rect::from_min_size(corner, size);
    let layout = Layout::left_to_right(Align::Center);
    let builder = UiBuilder::new().max_rect(rect.shrink2(vec2(4.0, 2.0)));
    ui.painter()
        .add(plate(rect, CUT, RAISED, Stroke::new(1.0, FLOOR)));
    let mut act = None;
    // Lies over the messages, so it takes no space of its own.
    let mut ui = ui.new_child(builder.layout(layout));
    ui.spacing_mut().item_spacing.x = 0.0;
    if choosing {
        for (n, color) in FACES.iter().enumerate() {
            if face_button(&mut ui, n, *color, t.faces[n], SIDE) {
                act = Some(Act::React(mark, n as u8));
                talk.reacting = None;
            }
        }
        return act;
    }
    if icon_button(&mut ui, Icon::React, t.react, SIDE, LICHEN).clicked() {
        talk.reacting = Some(mark);
    }
    if icon_button(&mut ui, Icon::Reply, t.reply, SIDE, LICHEN).clicked() {
        act = Some(Act::Reply(mark, line.quote()));
    }
    if mine && icon_button(&mut ui, Icon::Bin, t.unsay, SIDE, LICHEN).clicked() {
        act = Some(Act::Unsay(line.n));
    }
    act
}

fn face_button(ui: &mut Ui, face: usize, color: Color32, label: &str, side: f32) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(side, side), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let lit = response.hovered() || response.has_focus();
    if lit {
        ui.painter()
            .add(plate(rect, 4.0, RAISED_MORE, Stroke::NONE));
    }
    let size = if lit { 21.0 } else { 18.0 };
    carve::face(ui.painter(), face, rect.center(), size, color);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(label)
        .clicked()
}

fn draw_faces(ui: &mut Ui, call: &Call, line: &Line, t: &Text) -> Option<u8> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(5.0, 4.0);
        for (face, people) in &line.faces {
            let n = usize::from(*face);
            let (Some(color), Some(name)) = (FACES.get(n), t.faces.get(n)) else {
                continue;
            };
            let count = people.len().to_string();
            let mine = people.contains(&call.me);
            let number = clip(ui, &count, bold(13.0), CHALK, 40.0);
            let size = vec2(number.size().x + 38.0, 25.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let label = format!("{name} {count}");
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, mine, &label));
            let lit = response.hovered() || response.has_focus();
            let fill = if lit { RAISED_MORE } else { RAISED };
            let edge = if mine {
                Stroke::new(1.5, *color)
            } else {
                Stroke::NONE
            };
            let painter = ui.painter();
            painter.add(plate(rect, 4.0, fill, edge));
            let at = pos2(rect.left() + 16.0, rect.center().y);
            carve::face(painter, n, at, 16.0, *color);
            let at = pos2(rect.left() + 29.0, rect.center().y - number.size().y / 2.0);
            painter.galley(at, number, CHALK);
            let response = response.on_hover_cursor(CursorIcon::PointingHand);
            if response.on_hover_text(who(call, people)).clicked() {
                clicked = Some(*face);
            }
        }
    });
    clicked
}

fn draw_what(ui: &mut Ui, call: &Call, line: &Line, talk: &mut Talk, t: &Text) -> Option<Act> {
    let mark = line.mark();
    match &line.what {
        What::Unreadable => note(ui, t.unreadable),
        What::Text {
            text,
            reply,
            covered,
        } => {
            if let Some(quote) = reply {
                draw_quote(ui, quote, t);
            }
            if *covered && !talk.uncovered.contains(&mark) {
                if cover(ui, text, t) {
                    talk.uncovered.insert(mark);
                }
            } else {
                let text = RichText::new(text).font(body(TEXT)).color(PAPER);
                ui.add(Label::new(text).wrap());
            }
        }
        What::Picture {
            jpeg,
            width,
            height,
        } => {
            let size = vec2(f32::from(*width), f32::from(*height));
            let most = vec2(ui.available_width().min(420.0), 280.0);
            let size = size * (most.x / size.x).min(most.y / size.y).min(1.0);
            let (rect, response) =
                ui.allocate_exact_size(size.max(vec2(16.0, 16.0)), Sense::click());
            let label = format!("{}, {}", t.picture, line.name);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            if ui.is_rect_visible(rect) {
                match talk.album.get(ui.ctx(), mark, jpeg, false) {
                    Some(texture) => paint_picture(ui, texture, rect),
                    None => _ = ui.painter().add(plate(rect, 7.0, WELL, Stroke::NONE)),
                }
                if response.has_focus() {
                    crate::widgets::focus_ring(ui.painter(), rect, 7.0, AMBER);
                }
            }
            if response.on_hover_cursor(CursorIcon::ZoomIn).clicked() {
                return Some(Act::Open(mark));
            }
        }
        What::Poll {
            question,
            options,
            votes,
        } => return draw_poll(ui, call, mark, question, options, votes, t),
        What::Roll { sides, value } => draw_roll(ui, *sides, *value, t),
    }
    None
}

fn draw_quote(ui: &mut Ui, quote: &Quote, t: &Text) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
        carve::icon(ui.painter(), Icon::Reply, rect.center(), 15.0, EDGE);
        let color = carve::name_color(quote.badge).gamma_multiply(0.85);
        ui.label(RichText::new(&quote.name).font(bold(SMALL)).color(color));
        let width = ui.available_width();
        ui.label(clip(ui, gist(&quote.gist, t), body(SMALL), LICHEN, width));
    });
}

/// Blocks as long as the words they cover.
fn cover(ui: &mut Ui, text: &str, t: &Text) -> bool {
    let words = text.split_whitespace().take(12);
    let widths: Vec<_> = words
        .map(|w| (w.chars().count() as f32 * 7.5).clamp(12.0, 90.0))
        .collect();
    let most = ui.available_width() - 44.0;
    let mut size = 0.0;
    let fits = widths.iter().take_while(|w| {
        size += **w + 6.0;
        size <= most
    });
    let fits: Vec<_> = fits.copied().collect();
    let long = fits.iter().sum::<f32>() + fits.len() as f32 * 6.0;
    let (rect, response) = ui.allocate_exact_size(vec2(long + 40.0, 30.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, t.covered));
    let lit = response.hovered() || response.has_focus();
    let painter = ui.painter();
    let fill = if lit { RAISED_MORE } else { RAISED };
    painter.add(plate(rect, CUT, fill, Stroke::NONE));
    let y = rect.center().y;
    let at = pos2(rect.left() + 18.0, y);
    carve::icon(painter, Icon::Covered, at, 17.0, LICHEN);
    let mut x = rect.left() + 34.0;
    for width in fits {
        let block = Rect::from_min_size(pos2(x, y - 6.0), vec2(width, 12.0));
        painter.rect_filled(block, 0.0, EDGE);
        x += width + 6.0;
    }
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(t.covered)
        .clicked()
}

fn draw_poll(
    ui: &mut Ui,
    call: &Call,
    mark: Mark,
    question: &str,
    options: &[String],
    votes: &HashMap<PeerId, u8>,
    t: &Text,
) -> Option<Act> {
    let mut act = None;
    plated(ui, SLATE, Margin::same(14), |ui| {
        ui.set_width(ui.available_width().min(400.0));
        ui.spacing_mut().item_spacing.y = 6.0;
        let text = RichText::new(question).font(bold(TEXT)).color(CHALK);
        ui.add(Label::new(text).wrap());
        for (n, option) in options.iter().enumerate() {
            let n = n as u8;
            let people: Vec<_> = votes
                .iter()
                .filter(|(_, o)| **o == n)
                .map(|(p, _)| *p)
                .collect();
            let mine = people.contains(&call.me);
            let count = people.len().to_string();
            let size = vec2(ui.available_width(), 34.0);
            let (rect, response) = ui.allocate_exact_size(size, Sense::click());
            let label = format!("{option}, {}", (t.votes)(people.len()));
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, mine, &label));
            let painter = ui.painter();
            painter.add(plate(rect, CUT, WELL, Stroke::NONE));
            if !people.is_empty() {
                let share = people.len() as f32 / votes.len() as f32;
                let id = response.id.with("share");
                let share = ui
                    .ctx()
                    .animate_value_with_time(id, share, ui.style().animation_time);
                let bar = rect.with_max_x(rect.left() + rect.width() * share.max(0.08));
                let fill = if mine { RAISED_MORE } else { RAISED };
                painter.add(plate(bar, CUT, fill, Stroke::NONE));
            }
            if mine || response.hovered() || response.has_focus() {
                let edge = Stroke::new(1.5, if mine { CHALK } else { EDGE });
                painter.add(plate(rect, CUT, Color32::TRANSPARENT, edge));
            }
            let y = rect.center().y;
            let number = clip(ui, &count, bold(14.0), CHALK, 40.0);
            let right = rect.right() - 12.0 - number.size().x;
            let font = if mine { bold(14.5) } else { body(14.5) };
            let words = clip(ui, option, font, CHALK, right - rect.left() - 24.0);
            let at = pos2(rect.left() + 12.0, y - words.size().y / 2.0);
            painter.galley(at, words, CHALK);
            painter.galley(pos2(right, y - number.size().y / 2.0), number, CHALK);
            let mut response = response.on_hover_cursor(CursorIcon::PointingHand);
            if !people.is_empty() {
                response = response.on_hover_text(who(call, &people));
            }
            if response.clicked() {
                act = Some(Act::Vote(mark, n));
            }
        }
        small(ui, &(t.votes)(votes.len()));
    });
    act
}

/// A die lying on the table, six-sided whatever it was.
fn draw_roll(ui: &mut Ui, sides: u16, value: u16, t: &Text) {
    ui.horizontal(|ui| {
        let (rect, response) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::hover());
        let text = value.to_string();
        let label = format!("{text} {}", (t.rolled)(sides));
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &label));
        let c = rect.center();
        let at = |x: f32, y: f32| c + vec2(x, y);
        let painter = ui.painter();
        let face = |points: &[egui::Pos2], color| {
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        };
        let (front, side, top) = (at(-14.0, -10.0), at(14.0, -10.0), at(0.0, -22.0));
        face(&[front, top, side], CHALK);
        face(
            &[front, side, at(14.0, 14.0), at(0.0, 22.0), at(-14.0, 14.0)],
            PAPER,
        );
        face(
            &[side, at(20.0, -4.0), at(20.0, 8.0), at(14.0, 14.0)],
            LICHEN,
        );
        face(
            &[front, at(-20.0, -4.0), at(-20.0, 8.0), at(-14.0, 14.0)],
            LICHEN,
        );
        let size = if text.len() > 2 { 13.5 } else { 19.0 };
        let center = egui::Align2::CENTER_CENTER;
        painter.text(at(0.0, 3.0), center, text, bold(size), BASALT);
        note(ui, &(t.rolled)(sides));
    });
}

fn put_cursor_at_end(ui: &Ui, id: egui::Id, text: &str) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
    let end = CCursor::new(text.chars().count());
    state.cursor.set_char_range(Some(CCursorRange::one(end)));
    state.store(ui.ctx(), id);
}
