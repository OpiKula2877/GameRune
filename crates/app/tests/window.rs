//! Uses the window the way a person does. Two windows talk to each other on
//! this computer.
//!
//! Set `GAMERUNE_SHOTS` to a folder to also get pictures of every screen. Then
//! add `-- --test-threads=1`: graphics drivers crash when many devices are made
//! at the same moment.

use std::{path::Path, time::Duration};

use eframe::egui::{self, Event, Key, accesskit::Role};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use gamerune::{
    core::{Core, Wiring},
    text::Lang,
    theme,
    window::App,
};
use gamerune_net::{HostCode, Net, Target};
use iroh::EndpointAddr;

type Window = Harness<'static, App>;

fn window(dir: &Path, name: &str, host: Option<EndpointAddr>) -> Window {
    let wiring = Wiring {
        net: Box::new(Net::local),
        sound: false,
        target: Box::new(move |t| host.clone().map_or(t, Target::Address)),
        code: Box::new(|_| HostCode::None),
    };
    let mut core = Core::open(dir, wiring, |_| {}).unwrap();
    core.settings.name = name.into();
    let mut w = Harness::builder()
        .with_size(egui::vec2(1120.0, 700.0))
        .with_context_setup(|ctx| theme::install(ctx, false))
        .build_ui_state(
            |ui, app: &mut App| {
                app.logic(&ui.ctx().clone());
                app.ui(ui);
            },
            App::new(core),
        );
    w.run_steps(4);
    w
}

fn shot(w: &mut Window, name: &str) {
    if let Some(dir) = std::env::var_os("GAMERUNE_SHOTS") {
        // Let animations finish.
        w.run_steps(30);
        let path = Path::new(&dir).join(format!("{name}.png"));
        w.render().unwrap().save(path).unwrap();
    }
}

fn labels(w: &Window) -> Vec<String> {
    let all = w.get_all(egui_kittest::kittest::by());
    all.filter_map(|n| n.accesskit_node().label()).collect()
}

fn shows(w: &Window, text: &str) -> bool {
    w.query_all_by_label(text).next().is_some()
}

fn until(windows: &mut [&mut Window], what: &str, done: impl Fn(&[&mut Window]) -> bool) {
    for _ in 0..1000 {
        for w in windows.iter_mut() {
            w.run_steps(1);
        }
        if done(windows) {
            for w in windows.iter_mut() {
                w.run_steps(3);
            }
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let seen: Vec<_> = windows.iter().map(|w| labels(w)).collect();
    panic!("never happened: {what}\n{seen:#?}");
}

fn click(w: &mut Window, label: &str) {
    w.get_by_label(label).click();
    w.run_steps(3);
}

fn write(w: &mut Window, text: &str) {
    for c in text.chars() {
        w.event(Event::Text(c.into()));
        w.run_steps(2);
    }
}

fn press(w: &mut Window, key: Key) {
    w.key_press(key);
    w.run_steps(2);
}

fn hosted(dir: &Path) -> Window {
    let mut host = window(dir, "sam", None);
    click(&mut host, "Host a random code");
    until(&mut [&mut host], "hosting", |w| shows(w[0], "New room"));
    host
}

/// Lets a guest in and puts both into the squad.
fn together(a: &Path, b: &Path) -> (Window, Window) {
    let mut host = hosted(a);
    let address = host.state().core.local_addr();
    let mut guest = window(b, "dan", address);
    write(&mut guest, "14354");
    press(&mut guest, Key::Enter);
    until(&mut [&mut host, &mut guest], "a knock", |w| {
        shows(w[0], "dan wants in") && shows(w[1], "Waiting for the host to let you in")
    });
    shot(&mut host, "knock");
    shot(&mut guest, "waiting");
    click(&mut host, "Let in");
    until(&mut [&mut host, &mut guest], "inside", |w| {
        shows(w[1], "New room")
    });
    // One after the other, because rows move when someone changes rooms.
    for n in 1..=2 {
        click(if n == 1 { &mut host } else { &mut guest }, "Squad");
        until(&mut [&mut host, &mut guest], "in the squad", |w| {
            w.iter().all(|w| {
                let state = w.state().core.call.as_ref().unwrap().state.as_ref();
                state.unwrap().room(1).unwrap().members.len() == n
            })
        });
    }
    (host, guest)
}

#[test]
fn the_first_start_asks_only_for_a_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = window(dir.path(), "", None);
    shot(&mut w, "first");
    assert!(w.get_by_label("Continue").accesskit_node().is_disabled());
    write(&mut w, "sam");
    press(&mut w, Key::Enter);
    assert!(shows(&w, "Got a code from a friend?"));
    assert_eq!(w.state().core.settings.name, "sam");
    // The code field is ready to be typed into.
    write(&mut w, "1x4");
    assert_eq!(w.get_by_label("Code").value().as_deref(), Some("14"));
    assert!(w.get_by_label("Join").accesskit_node().is_disabled());
    shot(&mut w, "start");
}

#[test]
fn from_the_code_to_a_message_with_the_keyboard_alone() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut host, mut guest) = together(a.path(), b.path());

    // Typing does nothing until the chat is opened, because the push-to-talk
    // key may be a letter.
    write(&mut guest, "vvv");
    assert_eq!(
        guest.get_by_label("Message").value().unwrap_or_default(),
        ""
    );
    press(&mut guest, Key::Enter);
    assert!(guest.get_by_label("Message").is_focused());
    write(&mut guest, "jdem na to? příšerně žluťoučký kůň");
    press(&mut guest, Key::Enter);
    until(&mut [&mut host, &mut guest], "the message", |w| {
        w.iter()
            .all(|w| shows(w, "jdem na to? příšerně žluťoučký kůň"))
    });
    // Ready for the next one.
    assert!(guest.get_by_label("Message").is_focused());
    write(&mut guest, "mám čas do jedenácti");
    press(&mut guest, Key::Enter);
    press(&mut host, Key::Enter);
    write(&mut host, "minutka, stahuju update");
    press(&mut host, Key::Enter);
    until(&mut [&mut host, &mut guest], "both messages", |w| {
        w.iter()
            .all(|w| shows(w, "minutka, stahuju update") && shows(w, "mám čas do jedenácti"))
    });
    shot(&mut host, "chat");
}

#[test]
fn commands_work_and_explain_themselves() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = hosted(dir.path());
    write(&mut w, "/");
    assert!(w.get_by_label("Message").is_focused());
    assert!(shows(&w, "/join <room name>"));
    assert!(shows(&w, "/roll <sides>"));
    shot(&mut w, "commands");
    write(&mut w, "join squad");
    press(&mut w, Key::Enter);
    let here = |w: &Window| w.state().core.call.as_ref().unwrap().room().unwrap().id;
    until(&mut [&mut w], "in the squad", |w| here(w[0]) == 1);
    write(&mut w, "/mute");
    press(&mut w, Key::Enter);
    assert!(shows(&w, "Unmute"));
    write(&mut w, "/dance");
    press(&mut w, Key::Enter);
    assert!(shows(
        &w,
        "There is no such command. Type / to see them all."
    ));
    // Nothing that was written gets lost.
    assert_eq!(w.get_by_label("Message").value().as_deref(), Some("/dance"));
}

#[test]
fn rooms_are_made_and_changed_in_dialogs() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = hosted(dir.path());
    click(&mut w, "New room");
    write(&mut w, "Raid");
    click(&mut w, "Private");
    shot(&mut w, "room");
    click(&mut w, "Create");
    until(&mut [&mut w], "the room", |w| shows(w[0], "Raid"));
    click(&mut w, "Raid");
    until(&mut [&mut w], "inside", |w| shows(w[0], "Edit room"));
    click(&mut w, "Edit room");
    assert!(shows(&w, "A room stays private for good."));
    click(&mut w, "Delete room");
    until(&mut [&mut w], "gone", |w| !shows(w[0], "Raid"));
    // Escape closes a dialog without doing anything.
    click(&mut w, "New room");
    press(&mut w, Key::Escape);
    assert!(!shows(&w, "Create"));
}

#[test]
fn the_host_is_asked_before_ending_the_call_for_everyone() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut host, mut guest) = together(a.path(), b.path());
    click(&mut host, "dan");
    assert!(shows(&host, "Remove from server"));
    shot(&mut host, "person");
    press(&mut host, Key::Escape);
    click(&mut host, "Close server");
    assert!(shows(&host, "Close the server for everyone?"));
    shot(&mut host, "close");
    click(&mut host, "Stay");
    assert!(shows(&host, "New room"));
    click(&mut host, "Close server");
    let confirm = host.get_all_by_label("Close server").last().unwrap();
    confirm.click();
    host.run_steps(3);
    until(&mut [&mut guest], "told why", |w| {
        shows(w[0], "The host closed the server.")
    });
    assert!(shows(&guest, "Join sam's server"), "saved for next time");
    shot(&mut guest, "saved");
}

#[test]
fn settings_take_effect_at_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = window(dir.path(), "sam", None);
    click(&mut w, "Settings");
    shot(&mut w, "settings");
    click(&mut w, "Čeština");
    assert!(shows(&w, "Kdy zapnout mikrofon"));
    shot(&mut w, "settings-cs");
    drop(w);
    let w = window(dir.path(), "sam", None);
    assert_eq!(w.state().core.settings.lang, Lang::Cs);
    assert!(shows(&w, "Máš kód od kamaráda?"));
}

#[test]
fn the_fonts_have_every_letter_and_picture() {
    let ctx = egui::Context::default();
    theme::install(&ctx, true);
    for _ in 0..2 {
        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {});
        output.textures_delta.clear();
    }
    let czech = "áčďéěíňóřšťúůýžÁČĎÉĚÍŇÓŘŠŤÚŮÝŽ<>/'";
    ctx.fonts_mut(|f| {
        for font in [theme::body(15.0), theme::bold(15.0), theme::mono(15.0)] {
            assert!(f.has_glyphs(&font, czech), "{font:?}");
        }
        for s in &gamerune::symbols::ALL {
            assert!(f.has_glyphs(&theme::body(40.0), s.picture), "{}", s.en);
        }
    });
}

#[test]
fn nothing_is_a_nameless_button() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = hosted(dir.path());
    for page in ["Settings", "Join or host"] {
        click(&mut w, page);
        for n in w.get_all(egui_kittest::kittest::by()) {
            let n = n.accesskit_node();
            if matches!(
                n.role(),
                Role::Button | Role::TextInput | Role::ComboBox | Role::Tab
            ) {
                assert!(n.label().is_some_and(|l| !l.is_empty()), "{page}: {n:?}");
            }
        }
    }
}

fn hover(w: &mut Window, label: &str) {
    w.get_by_label(label).hover();
    w.run_steps(3);
}

#[test]
fn messages_can_be_answered_reacted_to_and_taken_back() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut host, mut guest) = together(a.path(), b.path());
    press(&mut guest, Key::Enter);
    write(&mut guest, "is everyone ready?");
    press(&mut guest, Key::Enter);
    until(&mut [&mut host, &mut guest], "the question", |w| {
        shows(w[0], "is everyone ready?")
    });

    // With the pointer.
    assert!(!shows(&host, "Reply"), "tools stay out of the way");
    hover(&mut host, "is everyone ready?");
    assert!(!shows(&host, "Delete for everyone"), "not my message");
    click(&mut host, "React");
    shot(&mut host, "faces");
    click(&mut host, "Fire");
    until(&mut [&mut host, &mut guest], "the reaction", |w| {
        w.iter().all(|w| shows(w, "Fire 1"))
    });
    click(&mut guest, "Fire 1");
    until(&mut [&mut host, &mut guest], "two reactions", |w| {
        w.iter().all(|w| shows(w, "Fire 2"))
    });
    hover(&mut host, "is everyone ready?");
    click(&mut host, "Reply");
    assert!(shows(&host, "Replying to dan"));
    write(&mut host, "almost");
    press(&mut host, Key::Enter);
    until(&mut [&mut host, &mut guest], "the answer", |w| {
        w.iter()
            .all(|w| shows(w, "almost") && w.query_all_by_label("is everyone ready?").count() == 2)
    });
    assert!(!shows(&host, "Replying to dan"));

    // With the keyboard alone.
    press(&mut guest, Key::Enter);
    assert!(guest.get_by_label("Message").is_focused());
    press(&mut guest, Key::ArrowUp);
    write(&mut guest, "1");
    until(&mut [&mut host, &mut guest], "a thumb", |w| {
        w.iter().all(|w| shows(w, "Thumbs up 1"))
    });
    press(&mut guest, Key::ArrowUp);
    shot(&mut guest, "answers");
    press(&mut guest, Key::Delete);
    until(&mut [&mut host, &mut guest], "taken back", |w| {
        // What is left is the quote in the answer.
        w.iter()
            .all(|w| w.query_all_by_label("is everyone ready?").count() == 1)
    });
}

#[test]
fn polls_dice_hidden_text_and_pictures_reach_the_others() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut host, mut guest) = together(a.path(), b.path());
    click(&mut host, "Start a poll");
    assert!(w_disabled(&host, "Ask"));
    write(&mut host, "Which map?");
    for (field, text) in [("Answer 1", "Harbour"), ("Answer 2", "Old mill")] {
        click(&mut host, field);
        write(&mut host, text);
    }
    shot(&mut host, "poll");
    click(&mut host, "Ask");
    until(&mut [&mut host, &mut guest], "the poll", |w| {
        w.iter().all(|w| shows(w, "Harbour, 0 votes"))
    });
    click(&mut guest, "Old mill, 0 votes");
    until(&mut [&mut host, &mut guest], "a vote", |w| {
        w.iter().all(|w| shows(w, "Old mill, 1 vote"))
    });

    click(&mut guest, "Roll a die");
    press(&mut guest, Key::Enter);
    write(&mut guest, "/hide the chest is a trap");
    press(&mut guest, Key::Enter);
    let hidden = "Hidden text, select to read";
    until(&mut [&mut host, &mut guest], "hidden text", |w| {
        shows(w[0], hidden)
    });
    assert!(!shows(&host, "the chest is a trap"));

    let picture = egui::ColorImage::filled([320, 200], egui::Color32::from_rgb(60, 140, 110));
    host.event(Event::PasteImage(picture.into()));
    until(&mut [&mut host, &mut guest], "a preview", |w| {
        shows(w[0], "Press Enter to send the picture")
    });
    press(&mut host, Key::Enter);
    until(&mut [&mut host, &mut guest], "the picture", |w| {
        w.iter().all(|w| shows(w, "Picture, sam"))
    });
    shot(&mut host, "things");
    click(&mut host, hidden);
    assert!(shows(&host, "the chest is a trap"));
    click(&mut guest, "Picture, sam");
    assert!(shows(&guest, "Copy picture"));
    shot(&mut guest, "picture");
    press(&mut guest, Key::Escape);
    assert!(!shows(&guest, "Copy picture"));
}

fn w_disabled(w: &Window, label: &str) -> bool {
    w.get_by_label(label).accesskit_node().is_disabled()
}

#[test]
fn a_new_sign_and_scenery_show_at_once_for_everyone() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mut host, mut guest) = together(a.path(), b.path());
    click(&mut guest, "Settings");
    click(&mut guest, "Raven");
    click(&mut guest, "Jade");
    click(&mut host, "Settings");
    click(&mut host, "Forge");
    until(&mut [&mut host, &mut guest], "the new looks", |w| {
        w.iter().all(|w| {
            let state = w.state().core.call.as_ref().unwrap().state.as_ref();
            let state = state.unwrap();
            let dan = state.peers.iter().find(|p| p.name == "dan").unwrap();
            state.look == 1 && (dan.badge.sign, dan.badge.color) == (1, 2)
        })
    });
}

#[test]
fn the_title_bar_does_what_the_one_of_windows_does() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = window(dir.path(), "sam", None);
    let sent = |w: &Window| {
        let commands = w.output().viewport_output.values();
        let all = commands.flat_map(|v| v.commands.clone());
        all.collect::<Vec<_>>()
    };
    for (label, wanted) in [
        ("Minimize", egui::ViewportCommand::Minimized(true)),
        ("Maximize", egui::ViewportCommand::Maximized(true)),
        ("Close window", egui::ViewportCommand::Close),
    ] {
        w.get_by_label(label).click();
        let mut seen = vec![];
        for _ in 0..3 {
            w.run_steps(1);
            seen.extend(sent(&w));
        }
        assert!(seen.contains(&wanted), "{label}: {seen:?}");
    }
    // A free spot of the landscape moves the window.
    let free = egui::pos2(700.0, 100.0);
    w.event(Event::PointerMoved(free));
    let button = |pressed| Event::PointerButton {
        pos: free,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    w.event(button(true));
    w.run_steps(1);
    assert!(sent(&w).is_empty(), "a click alone moves nothing");
    w.event(Event::PointerMoved(free + egui::vec2(30.0, 0.0)));
    let mut seen = vec![];
    for _ in 0..3 {
        w.run_steps(1);
        seen.extend(sent(&w));
    }
    assert_eq!(seen, [egui::ViewportCommand::StartDrag]);
}
