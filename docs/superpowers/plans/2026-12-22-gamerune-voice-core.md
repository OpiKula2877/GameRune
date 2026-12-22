# GameRune voice core Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Windows app in which friends host or join by code, talk in rooms with push-to-talk, and exchange text.

**Architecture:** All rules live in `proto` as pure state machines (`Hub` for the host, `Member` for each participant), so they are tested without a network. `net` moves their messages over iroh. `audio` turns microphone samples into packets and back. `app` is the egui window. The hosting user is an ordinary member joined over an in-memory link.

**Tech Stack:** Rust 1.99, iroh 1.7, eframe 0.38, cpal 0.18, opus-rs 0.1.42, rubato 5.1, nnnoiseless 0.5, postcard, blake3, x25519-dalek, chacha20poly1305.

**Spec:** `docs/superpowers/specs/2026-12-22-gamerune-voice-core-design.md`

## Results of the experiments

- Code lookup through a code-derived endpoint works on all four public iroh relays: 0.3 to 1.0 s when dialling all four at once. An unused code never answers, so "free" means no answer within 4 s.
- With two hosts on one code the newer one answers. When it leaves, the older one answers again.
- Codec: `opus-rs`. It encodes a 20 ms frame in 1.5 ms; `ruopus` needs 7 to 15 ms. Each decodes the other's packets.

## Global Constraints

- English is the default language; Czech is selectable. A missing translation must not compile.
- Codes are `XXX.XX`, digits only, except the secret words. No secret word appears in source, tests, docs, commit messages or the binary (UTF-8 or UTF-16). Real words live in the ignored file `.secrets.local`; public tests use the word `RUNE`.
- Voice: 48 kHz mono, 20 ms frames, Opus with FEC, QUIC datagrams. Text and control: one reliable stream.
- Private rooms: voice and text sealed with a member key; new key on every join and leave.
- Target 10 people. Data in `%APPDATA%\GameRune`; the device key is protected with DPAPI.
- Colours, type and layout as in the spec. Amber only for speech and focus.
- Commit only when the user asks.

## Review Focus

- Clipboard text such as ` 143.54\n` or `143,54`: accept the first after trimming, reject the second. (Task 1)
- Two members change a private room at the same moment: everyone ends on the same key. (Task 3)
- A name that is empty, very long or contains control characters: trimmed to 1 to 24 visible characters. (Task 2)
- The microphone is missing or unplugged during a call: the call continues, the app says so. (Task 5)
- The host's PC sleeps or loses its network: members see "Reconnecting" and return to the same room. (Task 4)

## Tasks

### Task 1: Codes and code entry (`crates/proto/src/code.rs`, `words.rs`)

**Produces:** `Code::{parse(&str)->Option<Code>, random(&mut impl FnMut()->u32)->Code, seed()->[u8;32], as_str(), Display}`; `WordTable::{built_in(), from_words(&[&str])}`; `CodeEntry::{new(WordTable), press(char)->bool, backspace(), paste(&str)->bool, clear(), text()->&str, merged()->bool, code()->Option<Code>}`

- [x] Tests: digits fill five places and stop; letters, space, dot and lowercase are ignored; only the first capital of a word starts word mode; in word mode only the next letter is accepted; a letter after a digit is ignored; backspace to empty splits the field; paste rules above; the seed differs between codes and is stable.
- [x] Local test: every line of `.secrets.local` can be typed with the built-in table, and every wrong key is refused at each step.
- [x] Implement. Steps are truncated BLAKE3 hashes of `prefix + letter`; `examples/hash_words.rs` prints the table.

### Task 2: Messages and the host's rules (`msg.rs`, `hub.rs`)

**Produces:** `ClientMsg`, `HostMsg`, `Snapshot`, `Room`, `Peer`, `RoomMode::{Voice,Silent,Private}`, `encode/decode`; `Hub::{new, knock, admit, decline, handle, disconnect, voice_targets}` returning `Vec<(PeerId, HostMsg)>`

- [x] Tests: a stranger waits and receives no state before admission; a trusted device enters at once; declined strangers wait 30 s; at most 5 wait; an 11th person is refused; joining a room leaves the previous one; voice goes only to the same room and never in Silent or Lobby; text reaches only members of that room; only the host deletes rooms; the lobby cannot be deleted; people in a deleted room return to the lobby; names are cleaned.

### Task 3: Handshake symbols and private rooms (`sas.rs`, `seal.rs`, `member.rs`)

**Produces:** `sas::{commit, symbols(SasInput)->[u8;4]}`; `KxKeys`; `Member::{handle(HostMsg)->Vec<Out>, seal_voice, open_voice, seal_text, open_text}`

- [x] Tests: both sides see the same symbols; a relayed handshake with other keys gives different symbols; a changed nonce fails the commitment; members read each other; the host outside the room cannot; a member who left cannot read later frames; a replayed or altered frame fails; simultaneous joins converge on one key; a key signed by the wrong device is refused.

### Task 4: Network (`crates/net`)

**Produces:** `Net::start(Config)`, `Command`, `Event`, `VoiceIn`, `Store`

- [x] Tests over local endpoints: host, knock, admit, chat, voice datagram, decline, reconnect to the same room after a cut connection, saved device enters without approval.
- [x] Tests over public relays (`--ignored`): code lookup, taken code refused, random host picks a free code.

### Task 5: Audio (`crates/audio`)

**Produces:** `Jitter`, `Mixer`, `Gate`, `Encoder`, `Engine::{start, set_talking, push, levels, errors}`

- [x] Tests: ordered output from shuffled packets; FEC or concealment for a lost one; late and duplicate packets dropped; delay returns to the target after a burst; the mix never exceeds 1.0; the gate opens for speech and stays shut for noise; 44.1 kHz input keeps its pitch.

### Task 6: Window (`crates/app`), after the look is approved

- [x] Tests: every text exists in both languages (compiler); all 64 symbols and Czech letters exist in the fonts; keyboard-only path from start screen to chat.
- [x] Push-to-talk through Raw Input (`crates/app/src/keys.rs`).
- [x] Start screen, main window, settings, waiting screen with symbols, saved servers.

### Task 7: Installer and final checks

- [x] Per-user NSIS installer; install, start, uninstall on this PC.
- [x] `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, secret-word scan of the repo and the release binary, RAM/CPU/latency measurement.
