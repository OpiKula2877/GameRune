//! Commands typed into the chat.

use crate::text::Text;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slash {
    Help,
    Mute,
    Deafen,
    Join(String),
    New(String),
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
    pub meaning: fn(&Text) -> &'static str,
    make: fn(String) -> Slash,
}

pub const COMMANDS: [Spec; 7] = [
    Spec {
        name: "join",
        argument: Some(|t| t.room_name),
        meaning: |t| t.slash_join,
        make: Slash::Join,
    },
    Spec {
        name: "new",
        argument: Some(|t| t.room_name),
        meaning: |t| t.slash_new,
        make: Slash::New,
    },
    Spec {
        name: "mute",
        argument: None,
        meaning: |t| t.slash_mute,
        make: |_| Slash::Mute,
    },
    Spec {
        name: "deafen",
        argument: None,
        meaning: |t| t.slash_deafen,
        make: |_| Slash::Deafen,
    },
    Spec {
        name: "code",
        argument: None,
        meaning: |t| t.slash_code,
        make: |_| Slash::Code,
    },
    Spec {
        name: "leave",
        argument: None,
        meaning: |t| t.slash_leave,
        make: |_| Slash::Leave,
    },
    Spec {
        name: "help",
        argument: None,
        meaning: |t| t.slash_help,
        make: |_| Slash::Help,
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
    if spec.argument.is_some() && argument.is_empty() {
        return Typed::Incomplete;
    }
    Typed::Command((spec.make)(argument.into()))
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
