# works-read

A Linux desktop app for keeping a lifetime reading list: every book,
article, film, or other work you have finished, stored as structured
records and shown as MLA citations grouped by the year you finished each
one.

**State:** early development. The app opens an empty window and does
nothing else yet. There is no release to install.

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

### Layout

| Crate | What it holds |
| --- | --- |
| `works-core` | Everything about the reading list itself. No user interface and no network. |
| `works-sandbox` | The limits the app puts on itself at startup. |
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
- **The app never runs other programs** and never hands a file or an
  address to another application. Those calls are banned in `clippy.toml`
  and the ban is enforced by `cargo clippy`.
- **No unsafe code** in the app's own crates: each begins with
  `#![forbid(unsafe_code)]`. The only unsafe blocks are in the sandbox
  crate's tests, where they make the system calls the limits should
  refuse.
- **The data folder and the log are yours alone** (modes 0700 and 0600).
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
