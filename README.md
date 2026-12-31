# works-read

A Linux desktop app for keeping a lifetime reading list: every book,
article, film, or other work you have finished, stored as structured
records and shown as MLA citations grouped by the year you finished each
one.

**State:** early development. The reading list can be stored, backed
up, exported, and imported, and each work is turned into an MLA
citation (seventh edition) by fixed rules. A command-line tool can add
to the list and print it. The app itself still opens an empty window.
There is no release to install.

## Building

works-read is written in Rust with GTK4 and libadwaita and is built as a
Flatpak.

### Flatpak

```sh
flatpak install --user flathub org.gnome.Sdk//51 \
    org.freedesktop.Sdk.Extension.rust-stable//26.08 org.flatpak.Builder
flatpak run org.flatpak.Builder --user --install --force-clean \
    _build build-aux/io.github.gdfekaris.WorksRead.yml
flatpak run io.github.gdfekaris.WorksRead
```

The build is fully offline: every crate is listed with its checksum in
`build-aux/cargo-sources.json`, which is generated from `Cargo.lock` by
[flatpak-cargo-generator](https://github.com/flatpak/flatpak-builder-tools/tree/master/cargo)
and must be regenerated whenever the lockfile changes:

```sh
flatpak run --filesystem="$PWD" --command=flatpak-cargo-generator \
    org.flatpak.Builder "$PWD/Cargo.lock" -o "$PWD/build-aux/cargo-sources.json"
```

### Development

The Rust version is pinned in `rust-toolchain.toml`. The app links
against GTK4 and libadwaita from the GNOME 51 SDK rather than the host
system, so Cargo runs inside the SDK with the pinned toolchain:

```sh
# Download crates on the host; the SDK shell below has no network.
cargo fetch

sdk() {
    flatpak run --socket=wayland --socket=fallback-x11 --device=dri \
        --filesystem="$PWD" --filesystem=~/.cargo --filesystem=~/.rustup \
        --env=PATH="$HOME/.cargo/bin:/usr/bin:/bin" \
        --env=CARGO_HOME="$HOME/.cargo" --env=RUSTUP_HOME="$HOME/.rustup" \
        --env=CARGO_TARGET_DIR="$PWD/target/sdk" --env=CARGO_NET_OFFLINE=true \
        --cwd="$PWD" --command=sh org.gnome.Sdk//51 -c "$*"
}

sdk cargo clippy --workspace --all-targets --all-features -- -D warnings
sdk cargo test --workspace
```

The crates that do not need GTK build and test on the host as well:

```sh
cargo test -p works-core -p works-cli -p works-sandbox
```

The other checks CI runs:

```sh
cargo fmt --all --check
cargo deny check
cargo audit
cargo vet --locked
```

### The command-line tool

`works-read-cli` works on the same reading list as the app, without a
window. It is for checking and moving the data, not for daily use.

```sh
cargo run -p works-cli -- init
cargo run -p works-cli -- add --title "A Title" --author "Family, Given" \
    --finished 2026-12-30
cargo run -p works-cli -- list --markdown
cargo run -p works-cli -- export ~/reading-list.json
cargo run -p works-cli -- --data-dir /another/folder import ~/reading-list.json
```

Run it with no arguments for every command and option. Built this way
it keeps its list in `~/.local/share/works-read`, which is not the
folder the Flatpak uses; point it at another with `--data-dir`.

### Layout

| Crate | What it holds |
| --- | --- |
| `works-core` | Everything about the reading list itself: the records, the database, backups, the data file, and the citation formatter. No user interface and no network. |
| `works-sandbox` | The limits the app and the command-line tool put on themselves at startup. |
| `works-cli` | `works-read-cli`, a command-line front end to the core. |
| `works-app` | The GTK application. |

## Security

The reading list is private and stays on your computer. The app is built
so that a mistake in it, or a hostile file given to it, can reach as
little as possible. Each claim below says how to check it.

- **The Flatpak has no access to your files.** Its permissions are the
  network, the display (Wayland, with X11 as a fallback), IPC, and the
  graphics device, and nothing else. Check with
  `flatpak info --show-permissions io.github.gdfekaris.WorksRead`; CI
  fails if the set ever differs.
- **The app makes no network connections yet.** The network permission
  is there for features still to come. No HTTP, TLS, or socket crate is
  allowed in the dependency graph: see the `[bans]` section of
  `deny.toml`, enforced by `cargo deny check`.
- **The app limits itself at startup,** before GTK starts
  (`crates/works-app/src/main.rs`, `crates/works-sandbox`). Landlock lets
  it change files only in its own folders and connect over TCP only to
  port 443, and never listen. A seccomp filter refuses every kind of
  socket but local and internet ones, and refuses io_uring. The tests in
  `crates/works-sandbox/tests` apply the limits and try to break them. If
  your kernel cannot enforce part of this, the app says so in a banner;
  the Flatpak sandbox still applies.
- **The command-line tool limits itself further,** since it only ever
  works on local files: it can change files only in the data folder and,
  for an export, the folder the file goes in; it can make no TCP
  connection at all and open no socket of any kind. `works-read-cli
  limits` prints what is in force, and `crates/works-cli/tests` runs the
  built program under those limits.
- **The app never runs other programs** and never hands a file or an
  address to another application. Those calls are banned in `clippy.toml`
  and the ban is enforced by `cargo clippy`.
- **No unsafe code** in the app's own crates: each begins with
  `#![forbid(unsafe_code)]`. The only unsafe blocks are in the sandbox
  crate's tests, where they make the system calls the limits should
  refuse.
- **The database is opened defensively**
  (`crates/works-core/src/storage/mod.rs`). SQLite is compiled in, with
  no extension loading. A file is opened only if it is a works-read
  database whose tables, indexes, and triggers are exactly the ones the
  app creates; anything else is refused, never repaired. Defensive mode
  is on, the schema is not trusted to run functions, no other database
  can be attached, and every table is `STRICT`.
- **Every SQL statement is fixed text.** Values reach SQLite only as
  bound parameters; a test reads the source and fails if a statement is
  ever built from a value.
- **A data file is read as untrusted.** Before one row is written, an
  import checks the file's size and version, every value against the
  rules the app applies to what you type, and every reference between
  records. It reads only into an empty list, in one transaction, so a
  refused file changes nothing
  (`crates/works-core/src/storage/datafile.rs`, with a set of damaged and
  hostile files in its tests).
- **Citations are made by fixed rules from stored fields**
  (`crates/works-core/src/mla`). The formatter reads no file, database,
  clock, or network, so the same record always gives the same citation.
  Its table of cases in `cases.rs` is the specification: one made-up
  work and its exact citation for every rule.
- **Stored text is never markup.** A citation is a list of spans, and
  each renderer (plain text, Markdown, HTML) escapes what it is given;
  the tests pass titles full of markup through each. The one notation
  read from stored text is a pair of asterisks for italics in a citation
  typed by hand.
- **A crash cannot leave the list half written.** Every change is one
  transaction, and tests copy the files as a power cut would leave them
  and open them again.
- **Backups are made by SQLite itself and checked** before they are
  kept: one before any upgrade of the database's format, and one on each
  day the list has changed. They are in the `backups` folder beside the
  database.
- **The data folder, the database, backups, exported files, and the log
  are yours alone** (modes 0700 and 0600).
  Every log line is filtered so that nothing shaped like an API key can
  be written and text from outside cannot forge a line
  (`crates/works-core/src/log.rs`).
- **Dependencies are checked.** `Cargo.lock` is committed and builds use
  it as locked. `cargo deny` checks advisories, licences, and sources;
  `cargo vet` requires every crate to be audited or explicitly accepted,
  with the records in `build-aux/supply-chain`.
- **No telemetry, crash reporting, update checks, or analytics.**

### Reporting a vulnerability

Please report security problems privately through
[GitHub's vulnerability reporting](https://github.com/gdfekaris/works-read/security/advisories/new)
rather than in a public issue.

## License

MIT. See `LICENSE`.
