//! The pictures two people compare before the host lets someone in.
//!
//! The order is part of the protocol: both computers send only the number.

use crate::text::Lang;

pub struct Symbol {
    pub picture: &'static str,
    pub en: &'static str,
    pub cs: &'static str,
}

impl Symbol {
    pub fn word(&self, lang: Lang) -> &'static str {
        match lang {
            Lang::En => self.en,
            Lang::Cs => self.cs,
        }
    }
}

/// Out of range cannot happen between honest devices, so it only must not crash.
pub fn get(number: u8) -> &'static Symbol {
    &ALL[usize::from(number) % ALL.len()]
}

const fn s(picture: &'static str, en: &'static str, cs: &'static str) -> Symbol {
    Symbol { picture, en, cs }
}

pub const ALL: [Symbol; gamerune_proto::sas::SYMBOLS] = [
    s("🐶", "dog", "pes"),
    s("🐱", "cat", "kočka"),
    s("🐭", "mouse", "myš"),
    s("🐰", "rabbit", "králík"),
    s("🐻", "bear", "medvěd"),
    s("🐷", "pig", "prase"),
    s("🐸", "frog", "žába"),
    s("🐵", "monkey", "opice"),
    s("🐧", "penguin", "tučňák"),
    s("🐟", "fish", "ryba"),
    s("🐙", "octopus", "chobotnice"),
    s("🐌", "snail", "šnek"),
    s("🐝", "bee", "včela"),
    s("🐢", "turtle", "želva"),
    s("🐍", "snake", "had"),
    s("🐴", "horse", "kůň"),
    s("🐘", "elephant", "slon"),
    s("🐳", "whale", "velryba"),
    s("🌲", "tree", "strom"),
    s("🌴", "palm", "palma"),
    s("🌵", "cactus", "kaktus"),
    s("🌷", "tulip", "tulipán"),
    s("🍄", "mushroom", "houba"),
    s("🌽", "corn", "kukuřice"),
    s("🍎", "apple", "jablko"),
    s("🍌", "banana", "banán"),
    s("🍒", "cherries", "třešně"),
    s("🍇", "grapes", "hrozny"),
    s("🍓", "strawberry", "jahoda"),
    s("🍕", "pizza", "pizza"),
    s("🍔", "burger", "burger"),
    s("🎂", "cake", "dort"),
    s("🍦", "ice cream", "zmrzlina"),
    s("🍺", "beer", "pivo"),
    s("🌙", "moon", "měsíc"),
    s("⭐", "star", "hvězda"),
    s("🔥", "fire", "oheň"),
    s("⛄", "snowman", "sněhulák"),
    s("🌂", "umbrella", "deštník"),
    s("🌈", "rainbow", "duha"),
    s("🎸", "guitar", "kytara"),
    s("🎺", "trumpet", "trubka"),
    s("🎻", "violin", "housle"),
    s("🔔", "bell", "zvonek"),
    s("🔑", "key", "klíč"),
    s("🔒", "lock", "zámek"),
    s("🔨", "hammer", "kladivo"),
    s("📖", "book", "kniha"),
    s("✂", "scissors", "nůžky"),
    s("⏰", "clock", "budík"),
    s("💡", "bulb", "žárovka"),
    s("🎁", "gift", "dárek"),
    s("🎈", "balloon", "balónek"),
    s("🏆", "trophy", "pohár"),
    s("👑", "crown", "koruna"),
    s("🏠", "house", "dům"),
    s("🚗", "car", "auto"),
    s("🚀", "rocket", "raketa"),
    s("✈", "plane", "letadlo"),
    s("⚓", "anchor", "kotva"),
    s("🚲", "bicycle", "kolo"),
    s("👻", "ghost", "duch"),
    s("💎", "diamond", "diamant"),
    s("👓", "glasses", "brýle"),
];
