//! The filter that refuses every socket, applied in a test process of
//! its own, since it cannot be lifted once applied.

// A test stops at the first thing that is not as it should be.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// The test tries to make sockets to check that the filter refuses them.
#![allow(clippy::disallowed_types)]

use std::io::ErrorKind;
use std::net::{TcpListener, UdpSocket};
use std::os::unix::net::{UnixDatagram, UnixListener};
use std::sync::Once;

fn limited() {
    static APPLY: Once = Once::new();
    APPLY.call_once(|| works_sandbox::deny_sockets().unwrap());
}

fn denied<T>(result: std::io::Result<T>) -> bool {
    matches!(&result, Err(e) if e.kind() == ErrorKind::PermissionDenied)
}

#[test]
fn no_socket_of_any_family_can_be_made() {
    limited();
    for family in [
        libc::AF_UNIX,
        libc::AF_INET,
        libc::AF_INET6,
        libc::AF_NETLINK,
        libc::AF_PACKET,
    ] {
        for kind in [libc::SOCK_STREAM, libc::SOCK_DGRAM] {
            // SAFETY: socket() takes plain integers; nothing is read or
            // written through memory. No descriptor is returned to close.
            let fd = unsafe { libc::socket(family, kind, 0) };
            assert_eq!(fd, -1, "family {family}");
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::EACCES),
                "family {family}"
            );
        }
    }
}

#[test]
fn the_standard_librarys_sockets_are_refused_too() {
    limited();
    assert!(denied(UdpSocket::bind("127.0.0.1:0")));
    assert!(denied(TcpListener::bind("127.0.0.1:0")));
    assert!(denied(UnixDatagram::pair()));
    let path = std::env::temp_dir().join(format!("works-sandbox-none-{}.sock", std::process::id()));
    assert!(denied(UnixListener::bind(&path)));
    assert!(!path.exists());
}

#[test]
fn files_are_untouched_by_the_filter() {
    limited();
    let path = std::env::temp_dir().join(format!("works-sandbox-none-{}.txt", std::process::id()));
    std::fs::write(&path, "still works").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "still works");
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn threads_started_before_and_after_are_covered() {
    let (go, wait) = std::sync::mpsc::channel::<()>();
    let before = std::thread::spawn(move || {
        wait.recv().unwrap();
        denied(UdpSocket::bind("127.0.0.1:0"))
    });
    limited();
    go.send(()).unwrap();
    assert!(before.join().unwrap());
    let after = std::thread::spawn(|| denied(UdpSocket::bind("127.0.0.1:0")));
    assert!(after.join().unwrap());
}
