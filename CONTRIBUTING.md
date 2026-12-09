# Contributing

Thanks for helping. Bug reports, new controllers and fixes are all welcome. The rules the code
follows, and the traps already found, are in [AGENTS.md](AGENTS.md); read it before a first pull
request, and point your AI tool at it if you use one.

## Building

Install [Rust](https://rustup.rs), CMake and a C compiler. On Linux, also the development files of
libudev, xkbcommon, Wayland, fontconfig and Vulkan. Then:

```sh
cargo build
target/debug/open-controller-ui --demo
```

The first build compiles SDL and takes several minutes. `--demo` shows example controllers, so
most of the window can be worked on without hardware. On Windows without Visual Studio's linker,
add `+stable-x86_64-pc-windows-gnu` after `cargo`.

To try the real thing, quit the installed copy first (`open-controller --quit`), run
`target/debug/open-controller`, and start the installed one again when you are done. Add
`--data-dir <folder>` to keep your own settings out of it.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

CI runs the same on Windows, Linux and macOS. `git config core.hooksPath .githooks` makes git
check the formatting before each commit.

## Pull requests

Keep one change per pull request and say what it fixes for a player. Every new interface string
needs English, Portuguese and Chinese text, or the build fails. For anything a player would
notice, propose a line for `## Unreleased` in `CHANGELOG.md`, written for them: short, plain, no
dashes. If `Cargo.lock` changes, run
`python scripts/third_party_notices.py`. Say what you tested on real hardware and what you could
not.

## Adding a controller

Most requests are a controller that is not on the list. The work is to find what the controller
tells the computer it is, then give it a name and a drawing:

1. Check it is not there already: `MODELS` and `ALIASES` in
   `crates/open-controller-core/src/models.rs`, and `left_out` in `scripts/models/sources.json`.
2. Get its USB ids from a real report (the app's Report a problem has them), never from a guess.
3. A pad that copies another controller's ids becomes an alias of that model; one with ids of its
   own gets a row of its own, with its sources in `scripts/models/sources.json`.
4. Give it a drawing in `assets/pads.json` if none fits.

The full steps are in [.claude/skills/add-controller/SKILL.md](.claude/skills/add-controller/SKILL.md).
Where the table's ids come from is in [scripts/models/README.md](scripts/models/README.md). A
controller OpenController reads from its own reports also gets a file in the test bench, described
in [crates/open-controller-core/src/testbench/README.md](crates/open-controller-core/src/testbench/README.md).
