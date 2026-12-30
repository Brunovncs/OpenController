# Working on OpenController

Notes for contributors and the AI tools they use. The human guide is
[CONTRIBUTING.md](CONTRIBUTING.md); how the program works is in [docs/design.md](docs/design.md).

## Layout

A Rust workspace with three crates:

- `crates/open-controller-core`: the engine (SDL 3 input, virtual controllers, hiding the
  originals), the models table, profiles, the interface text and the protocol between the two
  programs. Most logic and most tests live here.
- `crates/open-controller`: the resident process. It runs the engine, keeps `settings.json`
  and on Windows and Linux owns the tray icon.
- `crates/open-controller-ui`: the window (GPUI), a separate process that exists only while it
  is open and talks to the resident over a pipe.

What differs between systems sits behind `cfg` (`platform`, `linux/`, `macos.rs`, `win.rs`).

## Toolchain

`rust-toolchain.toml` asks for stable with clippy and rustfmt. SDL is built from source, so CMake
and a C compiler are needed too; the first build takes several minutes.

On Windows, a machine without Visual Studio's `link.exe` builds with the GNU toolchain:
`cargo +stable-x86_64-pc-windows-gnu ...`. A rustup override set on the main checkout does not
cover git worktrees or other folders, so pass the `+toolchain` explicitly there. Release builds
on CI use MSVC. Without the Windows SDK, `cargo build --profile local` replaces `--release`.

## Checks

CI runs these on Windows, Linux (x64 and ARM) and macOS; run them before a pull request:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

`cargo deny check` checks licenses and advisories (`deny.toml`).

Git hooks: `git config core.hooksPath .githooks` turns on a pre-commit hook that checks the
formatting, and the changelog rules when `CHANGELOG.md` or `README.md` is staged. It takes a few
seconds and runs no clippy. On Windows it uses the GNU toolchain; set `OC_TOOLCHAIN` to pick
another (empty for the default).

A bug fix comes with a test that fails without it. `crates/open-controller-core/src/engine/replay.rs`
runs the whole engine with pretend controllers and a timeline, which is enough for most of what users
report: players, receivers, profiles, reconnecting, lights.

## Rules the build or CI enforces

- **Interface text.** Every user-facing string is a field of a `Text` struct in
  `crates/open-controller-core/src/i18n/` with English, Brazilian Portuguese and Simplified
  Chinese (`i18n/zh.rs`) values. A field missing in any of them does not compile. New text for
  one area goes in a submodule of its own (as `i18n/lab.rs`) rather than the big `i18n.rs`.
- **No printing.** Library and program code may not use `println!`/`eprintln!` (clippy's
  `print_stdout` and `print_stderr` are denied outside tests, examples and build scripts). Use
  `open_controller_core::oc_log!`, which appends to `open-controller.log` in the data folder
  (one older `open-controller.log.old` is kept, and the home folder is written as `~`) and also
  prints to stderr in debug builds. Release builds on Windows have no console, so stderr goes
  nowhere there. A panic is written to `crash.log` with the last log lines. Where printing is the
  point (a command line flag's output), allow the lint at that spot.
- **Starting programs.** `std::process::Command::new` is disallowed (`clippy.toml`). Use
  `open_controller_core::proc::hidden(program)`, which on Windows keeps a console window from
  flashing up.
- `dbg!` and `todo!` are denied in the whole workspace.
- **Third-party notices.** Any change to `Cargo.lock`, even a `cargo update`, needs
  `python scripts/third_party_notices.py` in the same commit; CI compares `THIRD_PARTY_NOTICES.md`.
  Prefer no new dependencies.
- **Settings carry over.** `crates/open-controller/tests/settings/` holds a `settings.json` from
  every release that changed what it holds, and each must still load as it is. A new field in a
  type saved there (profiles, bindings, the lab's `Config`, `Prefs`) goes into `unreleased.json`,
  or the test fails; at the release, that file takes the version's name.
- **Changelog.** `CHANGELOG.md` opens with `## Unreleased`, and each release's section ends with
  "Settings carry over." (or says what happens to them). `crates/open-controller-core/tests/docs.rs`
  checks it.

## Traps

- Tests that load SDL's `gamecontrollerdb.txt` cannot run in parallel: SDL's mapping list breaks
  with two threads. Add such checks to `lines_for_one_firmware_by_its_name` in `sdl.rs` instead
  of a new test.
- SDL's hints belong to the whole process. A test that reads or sets one holds the lock the code uses
  (`ONE_AT_A_TIME` in `hidtap.rs`), or it fails now and then when another test changes it.
- A test that forces a race needs a deadline and pauses between tries, or it can starve the other
  thread and hang.
- Repeating a command to a controller can freeze it: the light sent every 5 seconds over Bluetooth
  froze the DualShock 4 in 1.0.4. Give a retry a limit, and stop it when the controller answers
  (`DS4_WAKES`).
- Code that compiles on every target, examples included, must not assume C types: `wchar_t` is
  `u16` on Windows and `u32` elsewhere, and `c_char` is unsigned on ARM. An example written for
  Windows only breaks the Linux ARM job (`clippy --all-targets -D warnings`); gate it with `cfg`.
- Line endings: everything is LF (`.gitattributes`) except `.ps1` files, which are CRLF. Python on
  Windows writes CRLF in text mode; open files with `newline='\n'`.
- `cargo build -p open-controller --example X` builds only the example; the resident's binary
  stays old.
- On Windows, DirectInput lists XInput controllers a second time as "Controller (name)"; the
  engine filters those (`device::is_twin`).
- `assets/pads.json` (generated by `scripts/pads`) is the one source of the controller drawings.

## Trying the window

`target/debug/open-controller-ui --demo` shows example controllers without hardware. These
environment variables change what it shows:

| Variable | Effect |
|---|---|
| `OPEN_CONTROLLER_LANG` | `en`, `pt` or `zh-cn`: the language. |
| `OPEN_CONTROLLER_THEME` | `light` or `dark`. |
| `OPEN_CONTROLLER_PAGE` | With `--demo`: `1` opens the first controller with a back button picked, another slot's number or `d10` (a device) its page, `settings` the settings. |
| `OPEN_CONTROLLER_SECTION` | With a page: `lab`, `motion`, `sticks`, `rumble`, `light` or `info`. |
| `OPEN_CONTROLLER_DEMO_STICKS` | Adds flight sticks, a wheel and more example devices. |
| `OPEN_CONTROLLER_DEMO_HINTS` | Adds two pads read through XInput, each with its hint. |
| `OPEN_CONTROLLER_DEMO_HIDDEN` | Two example controllers hidden, and the hidden ones shown. |
| `OPEN_CONTROLLER_DEMO_REST` | Every example controller at rest, for screenshots. |
| `OPEN_CONTROLLER_DEMO_EMPTY` | No controllers: the first screen as it is with nothing connected. |
| `OPEN_CONTROLLER_DEMO_NO_BUS` | Pretends ViGEmBus is missing. |
| `OPEN_CONTROLLER_DEMO_DS3` | Pretends a DualShock 3 is plugged in that only DsHidMini would read. |
| `OPEN_CONTROLLER_NO_VERSION` | Leaves the version out of the top bar. |
| `OPEN_CONTROLLER_PRETEND_VERSION` | Runs as an older version, to try the update. |
| `OPEN_CONTROLLER_REPORT_URL` | Sends Report a problem to a local copy of the website. |

To see the real window rather than whatever is on top of it, capture it with `PrintWindow`, as
`scripts/screenshot.ps1` does. The resident takes `--data-dir <folder>` to use other settings
than the installed app's, and `--smoke` to check that the engine comes up. Quit an installed
copy first (`open-controller --quit`): only one runs at a time.

## Writing for players

Text players read (the interface, `CHANGELOG.md`, `README.md`) is short and plain: no em or en
dashes, few bullets, no captions for what the interface already shows. A changelog line says what
changed for someone who plays, not how. Code comments say why, not what.
