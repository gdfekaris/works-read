//! works-read desktop application.

#![forbid(unsafe_code)]

mod app;
mod chosen_page;
mod citation;
mod details;
mod export_page;
mod filters;
mod form;
mod key_page;
mod list;
mod look;
mod pages;
mod pdf;
#[cfg(feature = "preview")]
mod preview;
mod trial;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use works_core::log::{Level, Limits, Log};
use works_core::paths::DataDir;
use works_sandbox::Enforced;

pub const APP_ID: &str = "io.github.gdfekaris.WorksRead";
/// The reading list's folder inside the app's data folder.
const FOLDER: &str = "works-read";
/// The file, among the app's settings, that says how the window looks.
const APPEARANCE_FILE: &str = "appearance";

fn main() {
    let (protections, start, appearance_file) = restrict_self();
    relm4::RelmApp::new(APP_ID).run::<app::App>(app::Init {
        protections,
        start,
        appearance_file,
    });
}

/// Makes the app's folders, then locks the app down before GTK or
/// anything else starts a thread or opens a socket, since threads
/// already running would escape the file limits. From then on it changes
/// files only in its own folders and connects over TCP only to port 443.
/// The Flatpak sandbox already keeps it from the owner's files, so if an
/// unusual kernel refuses a restriction, the app says so and carries on.
fn restrict_self() -> (app::Protections, app::Start, PathBuf) {
    use gtk::glib;
    // In the Flatpak these three are the app's alone. GTK and the
    // libraries under it keep their own files there too (font and shader
    // caches, settings), so each is writable as a whole, and the reading
    // list lives in a folder of its own inside the first.
    let (data_home, cache, config) = (
        glib::user_data_dir(),
        glib::user_cache_dir(),
        glib::user_config_dir(),
    );
    for dir in [&cache, &config] {
        let _ = std::fs::create_dir_all(dir);
    }
    #[cfg(not(feature = "preview"))]
    let folder = data_home.join(FOLDER);
    // A build for looking at the window during development may be
    // pointed at a made-up list. No released build has this.
    #[cfg(feature = "preview")]
    let folder = preview::data_folder().unwrap_or_else(|| data_home.join(FOLDER));
    let data_dir = DataDir::open(&folder);
    // The one setting, how the window looks, is kept apart from the
    // list: among the app's settings, not in the list's folder.
    #[cfg(not(feature = "preview"))]
    let appearance_file = config.join(FOLDER).join(APPEARANCE_FILE);
    // A development build keeps it with its made-up list, and leaves
    // the real setting alone.
    #[cfg(feature = "preview")]
    let appearance_file = match preview::data_folder() {
        Some(made_up) => made_up.join(APPEARANCE_FILE),
        None => config.join(FOLDER).join(APPEARANCE_FILE),
    };

    // Files picked through the file chooser are reached through the
    // document portal's folder; the graphics driver's devices live under
    // /dev.
    let portal = glib::user_runtime_dir().join("doc");
    let devices = Path::new("/dev");
    let mut writable = vec![data_home.as_path(), &cache, &config, &portal, devices];
    writable.push(&folder);
    let files = match works_sandbox::limit_access(&writable) {
        Ok(level) => level,
        Err(why) => {
            eprintln!("works-read: could not limit access: {why}");
            Enforced::Not
        }
    };
    let sockets = match works_sandbox::limit_sockets() {
        Ok(()) => true,
        Err(why) => {
            eprintln!("works-read: could not limit sockets: {why}");
            false
        }
    };
    let protections = app::Protections { files, sockets };

    let start = match data_dir {
        Ok(dir) => {
            note_start(&dir, &protections);
            app::Start::Ready(dir)
        }
        Err(problem) => {
            eprintln!("works-read: {problem}");
            app::Start::NoDataFolder(app::explain(&problem))
        }
    };
    (protections, start, appearance_file)
}

/// Writes the start of this run to the log. A log that cannot be written
/// is no reason to keep the owner from their list, so it is said on
/// standard error and no more.
fn note_start(dir: &DataDir, protections: &app::Protections) {
    let line = format!(
        "started works-read {}; file limits {:?}; socket filter {}",
        works_core::VERSION,
        protections.files,
        if protections.sockets { "on" } else { "off" }
    );
    let written = Log::open(&dir.logs(), Limits::DEFAULT)
        .and_then(|mut log| log.write(SystemTime::now(), Level::Info, &line));
    if let Err(problem) = written {
        eprintln!("works-read: {problem}");
    }
}
