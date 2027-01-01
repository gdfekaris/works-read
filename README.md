# works-read

A Linux desktop app for keeping a lifetime reading list: every book,
article, film, or other work you have finished, stored as structured
records and shown as MLA citations grouped by the year you finished each
one.

**State:** early development, usable by hand. The app shows the list
by year as MLA citations (seventh edition), with search, sorting, and
grouping; entries are added and corrected in a form; publishers,
people, and categories are kept in order on pages of their own; and the
list is written out as an OpenDocument, Word, or PDF document or as a
data file that holds everything. A list kept by hand in an OpenDocument
file can be imported from the command line. A book can be added from
photos of its cover, title page, and copyright page: Claude reads what
is printed, Open Library is asked about the ISBN, and the draft opens
in the form beside the photos for you to check before anything is
saved. That needs an API key from the Claude Console, which the app
keeps encrypted under a passphrase, with a monthly ceiling on what the
model may cost. Everything else works with no network and no key.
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

A reading list kept as an OpenDocument text file, with a line for each
year and MLA citations under it, can be brought in. `check-document`
changes nothing and says what an import would find; with `--review` it
also writes a page showing every entry it could not read and every
entry the app would now cite differently:

```sh
cargo run -p works-cli -- check-document ~/list.odt --review ~/review.html
cargo run -p works-cli -- import-document ~/list.odt
cargo run -p works-cli -- export-document ~/reading-list.odt
cargo run -p works-cli -- export-document ~/works-cited.docx --arrangement one-list
cargo run -p works-cli -- compare-documents ~/list.odt ~/reading-list.odt
```

Every paragraph of an imported document is kept word for word. An
entry is read into fields only if every part of it is recognised;
otherwise it is kept exactly as written and marked for review.

Many entries can be corrected at once from a corrections file, which
says for each work what the form would hold differently once corrected;
whatever it does not mention stays as it is. `revise` changes nothing
unless `--apply` is given; with `--review` it writes a page showing
each entry as it is and as it would become, and it names anything a
correction would empty. Every
correction passes the form's own checks, a work that has changed since
the file was made refuses the whole file, and the corrections are made
all together or not at all. The file's format is described at the top
of `crates/works-core/src/library/revise.rs`.

```sh
cargo run -p works-cli -- revise ~/corrections.json --review ~/corrections.html
cargo run -p works-cli -- revise ~/corrections.json --apply
```

Run it with no arguments for every command and option. Built this way
it keeps its list in `~/.local/share/works-read`, which is not the
folder the Flatpak uses; point it at another with `--data-dir`.

### Layout

| Crate | What it holds |
| --- | --- |
| `works-core` | Everything about the reading list itself: the records, the database, backups, the data file, the citation formatter, the document import, and the document export. No user interface and no network. |
| `works-keys` | The API key: the file it is saved in, encrypted under a passphrase, and the session that forgets it after fifteen minutes without use. |
| `works-net` | The only code that touches the network: HTTPS to the Claude API and to Open Library, and the client for the Claude Messages API. |
| `works-media` | Readying a photo to be sent: decoded within limits, turned upright, scaled down, and written again as a JPEG that holds only pixels. |
| `works-sandbox` | The limits the app and the command-line tool put on themselves at startup, and the tighter ones for a thread that decodes a photo. |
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
- **The app connects only when you ask it to** (testing the key, or
  sending photos you chose), and its connections can go to two hosts
  only: `api.anthropic.com` and `openlibrary.org`,
  over HTTPS on port 443. The list is one constant, `HOSTS` in
  `crates/works-net/src/http.rs`, checked when a request is built and
  again on every request the HTTP library is about to send. Redirects
  are not followed, no proxy is read from the environment, only TLS 1.3
  is offered, and only the certificate authorities whose roots are in
  `crates/works-net/src/roots` are trusted (their fingerprints are in
  `SHA256SUMS` there, to compare with Mozilla's list). The tests are in
  the same file.
- **One HTTP client and one TLS library, in one crate.** `deny.toml`
  allows `ureq` and `rustls` (with `ring`) only as dependencies of
  `works-net`, and bans every other HTTP, TLS, and socket crate
  anywhere in the dependency graph; `cargo deny check` enforces it.
- **The API key is never stored in the clear** (`crates/works-keys`).
  You may save it in a key file, encrypted with XChaCha20-Poly1305
  under a key that Argon2id (512 MiB, 3 passes) derives from a
  passphrase of at least 12 characters, or not save it at all and paste
  it each time. The file's header is authenticated, so weakened
  settings make it fail to open, and a wrong passphrase and a damaged
  file give the same error. There is no OS keychain, no environment
  variable, and no command that shows the key again. The app forgets
  the key after 15 minutes without use. This protects a key file that
  is copied, synced, or backed up; it does not protect against malware
  already running as you, which is why the app suggests a key made for
  it alone, with its own spending limit.
- **The key cannot leak through an error.** A test sends a made-up key
  through every way a request can fail, with the service's replies
  echoing it back, and requires that it appears in no message
  (`the_key_never_leaks` in `crates/works-net/src/messages/tests.rs`).
  A reply that repeats the key is refused whole.
- **The model is given no tools.** A request carries photos and a fixed
  instruction, and the reply is text held to a schema, which the app
  checks and shows to you before anything is saved. A test lists the
  only fields a request may have.
- **A photo leaves the computer as pixels alone.** Each one is decoded
  and written again as a new JPEG, so where and with what it was taken
  (EXIF, GPS, XMP, ICC, comments) is not sent; a test plants such data
  and checks the result segment by segment (`crates/works-media`). Only
  JPEG, PNG, and WebP are read, by decoders written in Rust, within
  limits on file size and pixels checked before decoding.
- **Photos are decoded on a confined thread** that can open no file,
  make or use no socket, and write only to standard output and error
  (`confine_thread` in `crates/works-sandbox`, tested in
  `tests/confine.rs`).
- **The app keeps no copy of a photo.** Photos are bytes in memory
  while one book is added, shown beside the form from memory, and
  dropped when the form closes; the types that hold them print only
  their size. A test runs a whole intake, with the entry saved and the
  log, usage records, catalog cache, and a backup written, then
  searches every file the app keeps for any stretch of the photos as
  chosen or as sent, and checks the chosen files are untouched
  (`an_intake_leaves_no_image_behind` in `crates/works-app/src/trial.rs`).
- **Nothing a model says is saved until you save it.** The draft opens
  in the same form as a typed entry, each field marked with where it
  came from, and is checked like anything typed.
- **The catalog is sent an ISBN and nothing else:** no key, no title,
  nothing about you beyond the app's name and version
  (`crates/works-net/src/catalog.rs`). Its answer only fills fields the
  photos did not show; where the two differ you are told and the
  photos' reading is kept. The answer is read field by field into
  lines of text, and kept in the database so the same ISBN is not asked
  for twice.
- **What a model says is only text.** A reply is read into a fixed
  record, field by field, within the same limits as text you type; a
  reply with anything else in it is refused whole
  (`crates/works-core/src/intake.rs`). The request is fixed text and
  the photos: nothing from your reading list is sent.
- **Spending has a hard ceiling** (30 US dollars a month unless you
  change it). Before a request is sent, the most it could cost is added
  to the month's total in the database, and the request is refused if
  that would pass the ceiling; the entry is corrected when the reply
  says what was used, and stays at its worst if the reply is lost
  (`crates/works-core/src/storage/usage.rs`). Only token counts and
  costs are recorded, never a prompt, a photo, or a reply.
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
- **Text from the list is never markup in the window.** Citations are
  drawn by the app's own widget from spans of text, with italics given
  as ranges (`crates/works-app/src/citation.rs`); the app builds no
  Pango markup from data. Everything else is set on widgets as plain
  text, with markup switched off before the text is given.
- **Files are saved through the system's save dialog.** That is what
  lets the Flatpak write where you choose with no permission to your
  folders. Saved files are readable by you alone.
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
  read from stored text is a pair of asterisks: for italics in a citation
  typed by hand, and around the name of a book that a title mentions.
- **A document to import is read as untrusted**
  (`crates/works-core/src/import/odt.rs`). It is a zip archive of XML,
  so its size, the number of its members, and what any member unpacks
  to are capped while reading, which stops a zip bomb early. Nothing is
  unpacked to disk and no name inside the archive is used as a path.
  XML that declares a document type is refused outright, so there are
  no entities to expand or follow. The tests include each of these
  attacks. The reader runs inside the command-line tool's own limits.
- **Exported documents are written by the app's own code.** It never
  starts an office program. Every piece of text is escaped for XML, and
  the tests pass titles full of markup through both writers and read
  the files back.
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

The app ships two typefaces, EB Garamond and Cinzel, under the SIL Open
Font License 1.1. The font files, their licences, and where they came
from are in `data/fonts`. The icon's drawings are in `data/icons`; the
PNG files beside them are rendered from those with `rsvg-convert`.
