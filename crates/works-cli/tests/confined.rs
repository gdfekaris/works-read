//! The built program, run as the owner would run it, to see that it
//! puts its limits on itself and still does its work under them.

// A test stops at the first thing that is not as it should be.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Only a test may start a program: the one under test.
#![allow(clippy::disallowed_types, clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::process::Command;

/// The program's output and whether it succeeded.
fn cli(data: &Path, words: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_works-read-cli"))
        .arg("--data-dir")
        .arg(data)
        .args(words)
        .env_clear()
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    )
}

fn fresh(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Whether this kernel has Landlock, by what the program itself reports.
fn landlock(limits: &str) -> bool {
    limits.starts_with("Files can be changed only in:")
}

#[test]
fn the_program_reports_the_limits_it_runs_under() {
    let data = fresh("cli-limits");
    let (ok, out, err) = cli(&data, &["limits"]);
    assert!(ok, "{err}");
    assert!(out.contains("Sockets of every kind: refused"), "{out}");
    // CI sets this, so that a runner without Landlock fails the run
    // rather than passing with the file limits unchecked.
    if std::env::var_os("WORKS_REQUIRE_LANDLOCK_NET").is_some() {
        assert!(landlock(&out), "{out}");
        assert!(out.contains("TCP connections: refused"), "{out}");
    }
    assert!(out.contains(&format!("  {}", data.display())), "{out}");
}

#[test]
fn a_list_is_made_filled_exported_and_imported_under_the_limits() {
    let (from, to, out) = (fresh("cli-from"), fresh("cli-to"), fresh("cli-out"));
    let (ok, _, err) = cli(&from, &["init"]);
    assert!(ok, "{err}");
    let (ok, said, err) = cli(
        &from,
        &[
            "add",
            "--title",
            "The Salt Road",
            "--author",
            "Okafor, Ada",
            "--finished",
            "2026-03-01",
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(said, "Added \"The Salt Road\", read in 2026.\n");
    let (ok, listed, err) = cli(&from, &["list"]);
    assert!(ok, "{err}");
    assert_eq!(
        listed,
        "2026 (1)\n  Okafor, Ada. The Salt Road. N.p.: n.p., n.d. Print.\n"
    );

    let file = out.join("list.json");
    let (ok, _, err) = cli(&from, &["export", file.to_str().unwrap()]);
    assert!(ok, "{err}");
    let (ok, _, err) = cli(&to, &["import", file.to_str().unwrap()]);
    assert!(ok, "{err}");
    assert_eq!(cli(&to, &["list"]).1, listed);
}

#[test]
fn a_failure_is_said_plainly_and_exits_unsuccessfully() {
    let data = fresh("cli-fail");
    let (ok, out, err) = cli(&data, &["import", "/no/such/file.json"]);
    assert!(!ok);
    assert!(out.is_empty());
    assert!(
        err.starts_with(
            "works-read-cli: The app could not read the data file at /no/such/file.json"
        ),
        "{err}"
    );
    let (ok, _, err) = cli(&data, &["frobnicate"]);
    assert!(!ok);
    assert!(
        err.contains("not understood: frobnicate") && err.contains("Usage:"),
        "{err}"
    );
}
