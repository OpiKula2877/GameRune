//! Commands typed into the chat.

use crate::text::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slash {
    Help,
    Mute,
    Deafen,
    Join(String),
    New(String),
    /// Sides of the die.
    Roll(u16),
    Hide(String),
    Poll,
    Code,
    Leave,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Nothing,
    Text(String),
    Command(Slash),
    /// The command needs something after its name.
    Incomplete,
    Unknown,
}

pub struct Spec {
    pub name: &'static str,
    /// What goes after the name, if anything.
    pub argument: Option<fn(&Text) -> &'static str>,
    /// It also works without it.
    pub optional: bool,
    pub meaning: fn(&Text) -> &'static str,
    make: fn(String) -> Option<Slash>,
}

pub const COMMANDS: [Spec; 10] = [
    Spec {
        name: "join",
        argument: Some(|t| t.room_name),
        optional: false,
        meaning: |t| t.slash_join,
        make: |a| Some(Slash::Join(a)),
    },
    Spec {
        name: "new",
        argument: Some(|t| t.room_name),
        optional: false,
        meaning: |t| t.slash_new,
        make: |a| Some(Slash::New(a)),
    },
    Spec {
        name: "roll",
        argument: Some(|t| t.sides),
        optional: true,
        meaning: |t| t.slash_roll,
        make: |a| match a.trim_start_matches(['d', 'D']) {
            "" => Some(Slash::Roll(6)),
            n => n.parse().ok().filter(|n| *n >= 2).map(Slash::Roll),
        },
    },
    Spec {
        name: "poll",
        argument: None,
        optional: false,
        meaning: |t| t.slash_poll,
        make: |_| Some(Slash::Poll),
    },
    Spec {
        name: "hide",
        argument: Some(|t| t.message),
        optional: false,
        meaning: |t| t.slash_hide,
        make: |a| Some(Slash::Hide(a)),
    },
    Spec {
        name: "mute",
        argument: None,
        optional: false,
        meaning: |t| t.slash_mute,
        make: |_| Some(Slash::Mute),
    },
    Spec {
        name: "deafen",
        argument: None,
        optional: false,
        meaning: |t| t.slash_deafen,
        make: |_| Some(Slash::Deafen),
    },
    Spec {
        name: "code",
        argument: None,
        optional: false,
        meaning: |t| t.slash_code,
        make: |_| Some(Slash::Code),
    },
    Spec {
        name: "leave",
        argument: None,
        optional: false,
        meaning: |t| t.slash_leave,
        make: |_| Some(Slash::Leave),
    },
    Spec {
        name: "help",
        argument: None,
        optional: false,
        meaning: |t| t.slash_help,
        make: |_| Some(Slash::Help),
    },
];

pub fn read(line: &str) -> Typed {
    let line = line.trim();
    if line.is_empty() {
        return Typed::Nothing;
    }
    let Some(command) = line.strip_prefix('/') else {
        return Typed::Text(line.into());
    };
    if command.starts_with('/') {
        return Typed::Text(command.into());
    }
    let (name, argument) = command.split_once(' ').unwrap_or((command, ""));
    let Some(spec) = COMMANDS.iter().find(|c| c.name.eq_ignore_ascii_case(name)) else {
        return Typed::Unknown;
    };
    let argument = argument.trim();
    if spec.argument.is_some() && !spec.optional && argument.is_empty() {
        return Typed::Incomplete;
    }
    (spec.make)(argument.into()).map_or(Typed::Incomplete, Typed::Command)
}

/// Commands that fit what has been typed so far.
pub fn offer(line: &str) -> impl Iterator<Item = &'static Spec> {
    let typed = line.strip_prefix('/').map(str::to_ascii_lowercase);
    COMMANDS.iter().filter(move |c| {
        typed.as_ref().is_some_and(|t| match t.split_once(' ') {
            Some((name, _)) => c.name == name,
            None => c.name.starts_with(t.as_str()),
        })
    })
}
