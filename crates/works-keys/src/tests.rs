use super::*;

/// A made-up key in the real shape; it was never issued.
fn key() -> ApiKey {
    ApiKey::new("  sk-ant-api03-TESTONLY-notarealkey-0000\n".into()).unwrap()
}

fn passphrase(text: &str) -> Passphrase {
    Passphrase::new(text.into()).unwrap()
}

/// Sealed with the weakest settings allowed, so tests run quickly.
fn sealed() -> Vec<u8> {
    seal(&key(), &passphrase("correct horse"), KdfParams::MINIMUM).unwrap()
}

fn cannot_open(result: Result<ApiKey, KeyFileError>) -> bool {
    matches!(result, Err(KeyFileError::CannotOpen))
}

#[test]
fn the_key_comes_back_with_the_right_passphrase() {
    let file = sealed();
    let opened = open(&file, &passphrase("correct horse")).unwrap();
    assert_eq!(opened.expose(), "sk-ant-api03-TESTONLY-notarealkey-0000");
}

#[test]
fn the_default_settings_open_too() {
    let pass = passphrase("correct horse");
    let file = seal(&key(), &pass, KdfParams::DEFAULT).unwrap();
    assert_eq!(open(&file, &pass).unwrap(), key());
}

#[test]
fn a_short_passphrase_cannot_lock_a_new_file() {
    for short in ["p", "eleven char", "\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}\u{e9}"] {
        let result = seal(&key(), &passphrase(short), KdfParams::MINIMUM);
        assert!(matches!(result, Err(KeyFileError::ShortPassphrase)));
    }
    // Twelve characters, counted as the owner sees them, not as bytes.
    let twelve = "\u{e9}".repeat(12);
    assert!(seal(&key(), &passphrase(&twelve), KdfParams::MINIMUM).is_ok());
}

#[test]
fn a_wrong_passphrase_is_refused() {
    let file = sealed();
    assert!(cannot_open(open(&file, &passphrase("correct horse "))));
    assert!(cannot_open(open(&file, &passphrase("Correct horse"))));
}

#[test]
fn changed_bytes_are_refused_with_the_same_error() {
    let file = sealed();
    let pass = passphrase("correct horse");
    let salt = HEADER_LEN - SALT_LEN;
    let nonce = HEADER_LEN;
    let sealed_at = HEADER_LEN + NONCE_LEN;
    // Every byte of the header before the salt fails before any key is
    // derived; past it, each changed byte costs a derivation, so the
    // salt, nonce, ciphertext, and tag are sampled at their ends and
    // middle.
    let header = (0..salt).filter(|at| *at != MAGIC.len());
    let sampled = [
        salt,
        salt + SALT_LEN / 2,
        nonce - 1,
        nonce,
        nonce + NONCE_LEN / 2,
        sealed_at - 1,
        sealed_at,
        sealed_at + (file.len() - sealed_at) / 2,
        file.len() - 16,
        file.len() - 1,
    ];
    for at in header.chain(sampled) {
        let mut changed = file.clone();
        changed[at] ^= 0x01;
        assert!(cannot_open(open(&changed, &pass)), "byte {at}");
    }
}

#[test]
fn a_later_format_is_named_and_an_earlier_one_refused() {
    let pass = passphrase("correct horse");
    let mut later = sealed();
    later[MAGIC.len()] = VERSION + 1;
    assert!(matches!(
        open(&later, &pass),
        Err(KeyFileError::NewerVersion)
    ));
    let mut earlier = sealed();
    earlier[MAGIC.len()] = 0;
    assert!(cannot_open(open(&earlier, &pass)));
}

#[test]
fn cut_or_lengthened_files_are_refused() {
    let file = sealed();
    let pass = passphrase("correct horse");
    for len in [0, 8, HEADER_LEN, HEADER_LEN + NONCE_LEN, file.len() - 1] {
        assert!(cannot_open(open(&file[..len], &pass)), "{len} bytes");
    }
    let mut longer = file.clone();
    longer.push(0);
    assert!(cannot_open(open(&longer, &pass)));
}

/// A file whose header states the given settings, with the rest left as
/// sealed.
fn with_settings(memory_kib: u32, passes: u32, lanes: u32) -> Vec<u8> {
    let mut file = sealed();
    let at = MAGIC.len() + 1;
    for (n, value) in [memory_kib, passes, lanes].into_iter().enumerate() {
        file[at + 4 * n..at + 4 * n + 4].copy_from_slice(&value.to_le_bytes());
    }
    file
}

#[test]
fn weakened_or_excessive_settings_are_refused_before_any_work() {
    let pass = passphrase("correct horse");
    for (m, t, p) in [
        (8, 1, 1),
        (64 * 1024 - 1, 3, 1),
        (64 * 1024, 2, 1),
        (64 * 1024, 3, 0),
        (u32::MAX, 3, 1),
        (64 * 1024, u32::MAX, 1),
        (64 * 1024, 3, 9),
    ] {
        let file = with_settings(m, t, p);
        let started = std::time::Instant::now();
        assert!(cannot_open(open(&file, &pass)));
        assert!(started.elapsed() < std::time::Duration::from_millis(50));
        assert_eq!(KdfParams::new(m, t, p), None);
    }
}

#[test]
fn each_file_has_its_own_salt_and_nonce() {
    let (a, b) = (sealed(), sealed());
    let salt = HEADER_LEN - SALT_LEN..HEADER_LEN;
    let nonce = HEADER_LEN..HEADER_LEN + NONCE_LEN;
    assert_ne!(a[salt.clone()], b[salt]);
    assert_ne!(a[nonce.clone()], b[nonce]);
}

#[test]
fn the_keys_are_not_in_the_file() {
    let file = sealed();
    for needle in [&b"sk-ant"[..], b"TESTONLY", b"correct horse"] {
        assert!(!file.windows(needle.len()).any(|w| w == needle));
    }
}

#[test]
fn secrets_never_print() {
    let shown = format!(
        "{:?} {:?} {:?}",
        key(),
        passphrase("correct horse"),
        open(&sealed(), &passphrase("wrong"))
    );
    assert!(!shown.contains("sk-"));
    assert!(!shown.contains("TESTONLY"));
    assert!(!shown.contains("correct horse"));
    assert!(!shown.contains("wrong"));
    assert!(shown.contains("hidden"));
    let error = open(&sealed(), &passphrase("wrong")).unwrap_err();
    assert_eq!(
        error.to_string(),
        "the passphrase is wrong or the key file is damaged"
    );
}

#[test]
fn keys_and_passphrases_are_checked() {
    assert!(ApiKey::new(String::new()).is_none());
    assert!(ApiKey::new("   ".into()).is_none());
    assert!(ApiKey::new("sk-ant has spaces".into()).is_none());
    assert!(ApiKey::new("sk-ant-é".into()).is_none());
    assert!(ApiKey::new("k".repeat(MAX_KEY_BYTES + 1)).is_none());
    assert!(ApiKey::new("k".repeat(MAX_KEY_BYTES)).is_some());
    assert!(Passphrase::new(String::new()).is_none());
    assert!(Passphrase::new(" ".into()).is_some());
    assert!(passphrase("correct horse").same_as(&passphrase("correct horse")));
    assert!(!passphrase("correct horse").same_as(&passphrase("correct horse ")));
    assert!(passphrase("correct horse").long_enough());
    assert!(!passphrase("short").long_enough());
}

/// A new, empty folder for one test.
fn folder() -> std::path::PathBuf {
    let suffix: [u8; 8] = random().unwrap();
    let name: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("works-keys-{name}"));
    std::fs::create_dir(&dir).unwrap();
    dir
}

#[test]
fn saved_files_are_private_and_replace_the_old_one_whole() {
    use std::os::unix::fs::PermissionsExt;

    let dir = folder();
    let path = dir.join("keys");
    assert!(load(&path).unwrap().is_none());
    save(&path, b"first").unwrap();
    save(&path, &sealed()).unwrap();
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let loaded = load(&path).unwrap().unwrap();
    assert_eq!(open(&loaded, &passphrase("correct horse")).unwrap(), key());
    let left: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
    assert_eq!(left.len(), 1, "no temporary file is left behind");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_oversized_file_is_not_read() {
    let dir = folder();
    let path = dir.join("keys");
    std::fs::write(&path, vec![0; 64 * 1024 + 1]).unwrap();
    assert!(matches!(load(&path), Err(KeyFileError::CannotOpen)));
    std::fs::remove_dir_all(&dir).unwrap();
}

/// How long opening takes, with the default settings or those in
/// `WORKS_KDF` as `memory_kib,passes,lanes`. Run on the owner's
/// machine, in release, to tune the defaults to about a second:
/// `cargo test --release -p works-keys -- --ignored --nocapture`.
#[test]
#[ignore]
fn time_to_open() {
    let params = std::env::var("WORKS_KDF")
        .ok()
        .map_or(KdfParams::DEFAULT, |text| {
            let n: Vec<u32> = text.split(',').map(|n| n.trim().parse().unwrap()).collect();
            KdfParams::new(n[0], n[1], n[2]).expect("settings out of range")
        });
    let pass = passphrase("correct horse");
    let file = seal(&key(), &pass, params).unwrap();
    let runs = 5;
    let started = std::time::Instant::now();
    for _ in 0..runs {
        open(&file, &pass).unwrap();
    }
    let each = started.elapsed() / runs;
    println!(
        "{} KiB, {} passes, {} lanes: {each:?} to open",
        params.memory_kib, params.passes, params.lanes
    );
}

/// Bytes that look random but are the same on every run, so a failure
/// can be repeated.
struct Bytes(u64);

impl Bytes {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit).unwrap()).unwrap()
    }

    fn vec(&mut self, longest: usize) -> Vec<u8> {
        let len = self.below(longest + 1);
        (0..len).map(|_| self.next().to_le_bytes()[0]).collect()
    }
}

/// Any bytes are refused without a crash; random bytes never get past
/// the header, so this is quick.
#[test]
fn any_file_is_refused_safely() {
    let mut bytes = Bytes(0x9e37_79b9_7f4a_7c15);
    let pass = passphrase("correct horse");
    for _ in 0..512 {
        assert!(open(&bytes.vec(512), &pass).is_err());
    }
    // The same with part of a true header in front.
    let file = sealed();
    for _ in 0..512 {
        let mut made = file[..bytes.below(MAGIC.len() + 2)].to_vec();
        made.extend(bytes.vec(64));
        if made.len() > HEADER_LEN {
            // Settings no key is derived for: far too many lanes.
            made[MAGIC.len() + 9..MAGIC.len() + 13].fill(0xff);
        }
        assert!(open(&made, &pass).is_err());
    }
}

/// What was decrypted is taken as a key or refused, never a crash, and
/// only as exactly the bytes stored.
#[test]
fn any_plaintext_is_unpacked_safely() {
    let mut bytes = Bytes(0x2545_f491_4f6c_dd1d);
    let mut accepted = 0;
    for _ in 0..2048 {
        let mut plain = bytes.vec(48);
        if bytes.below(2) == 0 {
            // Half the time printable, so that some are accepted.
            for b in &mut plain {
                *b = b'!' + *b % 94;
            }
        }
        if let Ok(key) = key_from(&plain) {
            assert_eq!(key.expose().as_bytes(), plain);
            accepted += 1;
        }
    }
    assert!(accepted > 500);
    assert!(key_from(b"").is_err());
    assert!(key_from(b" sk-padded").is_err());
    assert!(key_from(b"sk-padded\n").is_err());
}

/// A sealed file with any bytes changed never opens. Each case derives
/// a key at the minimum settings, 64 MiB.
#[test]
fn a_changed_file_never_opens() {
    let mut bytes = Bytes(0xd1b5_4a32_d192_ed03);
    let file = sealed();
    let pass = passphrase("correct horse");
    for _ in 0..24 {
        let mut changed = file.clone();
        for _ in 0..=bytes.below(3) {
            let at = bytes.below(changed.len());
            changed[at] ^= u8::try_from(1 + bytes.below(255)).unwrap();
        }
        if changed != file {
            assert!(open(&changed, &pass).is_err());
        }
    }
}
