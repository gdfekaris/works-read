//! The limits for a program that never uses the network, applied in a
//! test process of their own, since they cannot be lifted once applied.

// A test stops at the first thing that is not as it should be.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// The test listens and connects to check that the limits refuse it.
#![allow(clippy::disallowed_types)]

use std::fs;
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use works_sandbox::{Enforced, HTTPS_PORT, limit_writes};

fn denied<T: std::fmt::Debug>(result: std::io::Result<T>) -> bool {
    matches!(&result, Err(e) if e.kind() == ErrorKind::PermissionDenied)
}

/// The Landlock ABI the kernel offers, or 0 where it has none.
fn kernel_abi() -> i64 {
    // SAFETY: with no attributes and the version flag, the call only
    // returns the ABI version; it reads and writes no memory.
    let abi = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            std::ptr::null::<libc::c_void>(),
            0usize,
            1u32,
        )
    };
    abi.max(0)
}

/// Run as a program of its own, without the test runner's threads, since
/// the limits refuse to apply while other threads are running.
fn main() {
    let abi = kernel_abi();
    if std::env::var_os("WORKS_REQUIRE_LANDLOCK_NET").is_some() {
        assert!(abi >= 4, "Landlock ABI {abi} cannot check TCP; 4 is needed");
    }
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("landlock-offline");
    let _ = fs::remove_dir_all(&base);
    let (data, out, other) = (base.join("data"), base.join("out"), base.join("other"));
    for dir in [&data, &out, &other] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(other.join("kept.txt"), "kept").unwrap();
    // Listening before the limits, as nothing may after them.
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();

    let enforced = limit_writes(&[&data, &out]).unwrap();
    if enforced == Enforced::Not {
        eprintln!("skipped: Landlock is not available on this kernel");
        return;
    }

    // Both allowed folders can be written; nothing else can.
    fs::write(data.join("list.sqlite"), "x").unwrap();
    fs::write(out.join("export.json"), "x").unwrap();
    assert_eq!(fs::read_to_string(other.join("kept.txt")).unwrap(), "kept");
    assert!(denied(fs::write(other.join("kept.txt"), "changed")));
    assert!(denied(fs::write(other.join("new.txt"), "new")));
    assert!(denied(fs::remove_file(other.join("kept.txt"))));
    assert!(denied(fs::write(
        std::env::temp_dir().join("works-read-escape.txt"),
        "x"
    )));

    // No TCP at all where the kernel checks it: not even to the HTTPS
    // port the app itself may use.
    if abi >= 4 {
        assert!(denied(TcpListener::bind("127.0.0.1:0")));
        assert!(denied(TcpStream::connect(("127.0.0.1", port))));
        assert!(denied(TcpStream::connect(("127.0.0.1", HTTPS_PORT))));
    }
    drop(listener);
    println!("landlock offline: ok");
}
