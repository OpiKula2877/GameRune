use gamerune_proto::code::{Code, CodeEntry, WordTable};

fn entry() -> CodeEntry {
    CodeEntry::new(WordTable::from_words(&["RUNE", "RAVEN", "OWLs"]))
}

fn typed(keys: &str) -> CodeEntry {
    let mut e = entry();
    keys.chars().for_each(|c| {
        e.press(c);
    });
    e
}

#[test]
fn five_digits_make_a_code() {
    let e = typed("14354");
    assert_eq!(e.code().unwrap().to_string(), "143.54");
    assert!(!e.merged());
}

#[test]
fn four_digits_are_not_a_code() {
    assert_eq!(typed("1435").code(), None);
}

#[test]
fn a_sixth_digit_is_refused() {
    let mut e = typed("14354");
    assert!(!e.press('9'));
    assert_eq!(e.text(), "14354");
}

#[test]
fn keys_other_than_digits_are_refused() {
    let mut e = entry();
    for c in ['a', 'r', 'X', ' ', '.', ',', '-', 'ř', '٣'] {
        assert!(!e.press(c), "{c:?} was accepted");
    }
    assert_eq!(e.text(), "");
}

#[test]
fn first_capital_of_a_word_merges_the_boxes() {
    let mut e = entry();
    assert!(e.press('R'));
    assert!(e.merged());
}

#[test]
fn a_word_accepts_only_its_next_letter() {
    let mut e = typed("R");
    for c in ('A'..='Z').chain('a'..='z').chain('0'..='9') {
        let mut probe = e.clone();
        assert_eq!(probe.press(c), c == 'U' || c == 'A', "after R: {c}");
    }
    assert!(e.press('U'));
    assert!(!e.press('V'));
    assert!(!e.press('n'));
    assert!(e.press('N'));
    assert_eq!(e.code(), None);
    assert!(e.press('E'));
    assert_eq!(e.code().unwrap().as_str(), "RUNE");
    assert!(!e.press('E'));
}

#[test]
fn a_letter_after_a_digit_is_refused() {
    let mut e = typed("1");
    assert!(!e.press('R'));
    assert!(!e.merged());
}

#[test]
fn deleting_the_word_splits_the_boxes_again() {
    let mut e = typed("RU");
    e.backspace();
    assert!(e.merged());
    e.backspace();
    assert!(!e.merged());
    e.backspace();
    assert!(e.press('7'));
}

#[test]
fn paste_accepts_only_a_whole_code() {
    for (text, ok) in [
        ("143.54", true),
        (" 143.54\r\n", true),
        ("143,54", false),
        ("14354", false),
        ("143.5", false),
        ("143.545", false),
        ("RUNE", false),
        ("", false),
    ] {
        let mut e = typed("99");
        assert_eq!(e.paste(text), ok, "{text:?}");
        assert_eq!(e.text(), if ok { "14354" } else { "99" });
    }
}

#[test]
fn lookup_seed_is_stable_and_distinct() {
    let a = Code::parse("143.54").unwrap();
    assert_eq!(a.seed(), typed("14354").code().unwrap().seed());
    assert_ne!(a.seed(), Code::parse("143.55").unwrap().seed());
    assert_ne!(a.seed(), typed("RUNE").code().unwrap().seed());
}

#[test]
fn random_codes_cover_the_range_evenly() {
    let mut n = 0u32;
    let mut next = || {
        n = n.wrapping_add(0x9E37_79B9);
        n
    };
    let mut first = [0; 10];
    for _ in 0..10_000 {
        let c = Code::random(&mut next).to_string();
        assert!(Code::parse(&c).is_some(), "{c}");
        first[(c.as_bytes()[0] - b'0') as usize] += 1;
    }
    assert!(first.iter().all(|n| (800..1200).contains(n)), "{first:?}");
}

/// Reads the real words from the git-ignored file, so they never appear here.
#[test]
fn built_in_words_can_be_typed_and_nothing_else() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../.secrets.local");
    let Ok(words) = std::fs::read_to_string(path) else {
        eprintln!("SKIPPED: .secrets.local is not present");
        return;
    };
    let words: Vec<&str> = words.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(words.len(), 3);
    for (i, w) in words.iter().enumerate() {
        let mut e = CodeEntry::new(WordTable::built_in());
        for (at, right) in w.chars().enumerate() {
            assert!(e.code().is_none(), "word {i} finished early at {at}");
            for c in (' '..='~').filter(|c| *c != right) {
                let other =
                    at == 0 && (c.is_ascii_digit() || words.iter().any(|w| w.starts_with(c)));
                assert_eq!(e.clone().press(c), other, "word {i}, place {at}");
            }
            assert!(e.press(right), "word {i}, place {at}");
        }
        assert!(e.code().is_some(), "word {i}");
    }
}
