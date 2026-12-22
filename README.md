# GameRune

Voice and text chat for playing games with friends. One person hosts, everyone else joins with a short code such as `143.54`.

GameRune is a native Windows app written in Rust. There is no account and no central server: connections go directly between computers, and fall back to public [iroh](https://docs.iroh.computer/concepts/relays) relays when a direct path is not possible.

## Status

Early development. There is no published release yet, but you can build the app and its installer yourself.

What works: hosting and joining by code, a lobby, named rooms, voice with push-to-talk or voice activation, text messages, encrypted private rooms, saved servers, and an English or Czech interface. The soundboard, shared music, host takeover and phone access come later.

## Using it

1. The host picks **Host a random code** and passes the code on.
2. A friend types it and picks **Join**.
3. Both now see four symbols. If they match, the host picks **Let in**. If they do not, someone is between you.

The host lets each device in once. After that it appears under **Saved** and joins without a code whenever the host is online.

Hold `V` to talk, also while a game is in front. The key, the microphone and the language are in **Settings**. Press Enter to write a message, or `/` for commands.

Everything is encrypted between each computer and the host. The host passes voice and text on, so the host's computer can read them, except in private rooms: those are sealed with a key only the people inside have.

## Building

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```powershell
cargo run --release -p gamerune
```

For the installer, which ends up in `dist`:

```powershell
cargo install cargo-packager --locked
cargo packager --release -p gamerune
```

It installs for the current Windows account and needs no administrator. It is not signed, so Windows SmartScreen warns about it.

`gamerune.exe --data <folder>` keeps its settings and identity in another folder, which also lets two copies run side by side.

## Tests

```powershell
cargo test --workspace
```

Some tests are skipped by default: `--test public_relays` needs the internet, `--test delay` needs a quiet computer, and one test in `--test keys` presses a real key. Add `-- --ignored` to run them.

## Documents

- [Original brief](docs/brief.md) (Czech)
- [Voice core design](docs/superpowers/specs/2026-12-22-gamerune-voice-core-design.md) (Czech)

The fonts are Atkinson Hyperlegible Next and Mono by the Braille Institute, under the [SIL Open Font License](crates/app/assets/fonts/OFL-Next.txt).
