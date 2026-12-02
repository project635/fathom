//! Fathom's lock: an optional unlock step for the stick app, its text
//! session and Fathom for Windows.
//!
//! Unlock with any of:
//!   - a 6-digit code from Google Authenticator (or any TOTP app: RFC 6238,
//!     SHA-1, 30-second steps, set up by scanning a QR code Fathom shows);
//!   - the PIN (6–12 digits), which also works when the PC's clock is wrong;
//!   - a single-use recovery code shown once at setup.
//!
//! The setup lives in `Fathom/lock.json` on FATHOM-DATA. The PIN and
//! recovery codes are stored only as Argon2id hashes; the authenticator
//! secret has to be stored as-is to check codes. This is a lock, not
//! encryption: someone with the stick and another computer can delete the
//! file. Wrong guesses add a delay that grows with each one, kept in
//! `Fathom/lock-state.json` so restarting does not reset it.

use std::path::{Path, PathBuf};

use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};

pub const LOCK_FILE: &str = "lock.json";
pub const STATE_FILE: &str = "lock-state.json";
pub const PIN_MIN: usize = 6;
pub const PIN_MAX: usize = 12;
pub const RECOVERY_CODES: usize = 10;
const STEP: i64 = 30;

/// The saved setup.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LockFile {
    pub version: u32,
    /// Authenticator secret, base32 (as in the QR code).
    pub secret: String,
    /// Argon2id hash of the PIN (PHC string).
    pub pin: String,
    /// Argon2id hashes of the recovery codes not used yet.
    pub recovery: Vec<String>,
    /// Unix seconds.
    pub created: i64,
}

/// Wrong-guess bookkeeping.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LockState {
    pub failures: u32,
    /// Unix seconds before which no guess is checked.
    pub wait_until: i64,
    /// Unix seconds of the last successful unlock.
    pub last_unlock: Option<i64>,
    /// How it was unlocked last: "code", "pin" or "recovery".
    pub last_method: Option<String>,
}

/// What the UI shows.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct LockStatus {
    /// A lock is set up.
    pub enabled: bool,
    /// This session is unlocked (always true when there is no lock).
    pub unlocked: bool,
    /// Seconds to wait before the next try.
    pub wait_secs: u32,
    /// The lock file exists but cannot be read: Fathom stays locked.
    pub damaged: bool,
    pub recovery_left: u32,
    /// Where the setup is kept, for the Security page.
    pub location: Option<String>,
}

/// How an unlock succeeded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub enum Method {
    Code,
    Pin,
    Recovery,
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Method::Code => "code",
            Method::Pin => "pin",
            Method::Recovery => "recovery",
        }
    }
}

// --- Time-based codes (RFC 4226 / RFC 6238) -------------------------------------------

/// The 6-digit code for one 30-second step.
pub fn hotp(secret: &[u8], counter: u64) -> u32 {
    let mut mac = <Hmac<sha1::Sha1>>::new_from_slice(secret).expect("HMAC takes any key length");
    mac.update(&counter.to_be_bytes());
    let h = mac.finalize().into_bytes();
    let off = (h[19] & 0x0f) as usize;
    let bin = u32::from_be_bytes([h[off] & 0x7f, h[off + 1], h[off + 2], h[off + 3]]);
    bin % 1_000_000
}

/// The code at Unix time `t`.
pub fn totp(secret: &[u8], t: i64) -> u32 {
    hotp(secret, (t.div_euclid(STEP)) as u64)
}

/// True when `code` matches at `now`, allowing one step either side and
/// whole-hour clock offsets: Windows keeps the PC clock in local time, which
/// Linux on the stick reads as UTC. Time zones run from UTC−12 to UTC+14, so
/// the true time is the clock's time from 14 hours earlier to 12 hours later.
fn code_matches(secret: &[u8], code: u32, now: i64) -> bool {
    let mut hit = false;
    for hours in -14..=12i64 {
        for step in -1..=1i64 {
            // Every candidate is checked (no early exit), so timing says nothing.
            hit |= totp(secret, now + hours * 3600 + step * STEP) == code;
        }
    }
    hit
}

// --- Base32 (RFC 4648, no padding), as authenticator apps expect ---------------------

const B32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

pub fn base32(data: &[u8]) -> String {
    let mut out = String::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for &b in data {
        buf = (buf << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            out.push(B32[((buf >> (bits - 5)) & 31) as usize] as char);
            bits -= 5;
        }
    }
    if bits > 0 {
        out.push(B32[((buf << (5 - bits)) & 31) as usize] as char);
    }
    out
}

pub fn unbase32(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut buf, mut bits) = (0u32, 0u32);
    for c in s.chars().filter(|c| !c.is_whitespace() && *c != '=') {
        let v = B32.iter().position(|&x| x as char == c.to_ascii_uppercase())? as u32;
        buf = (buf << 5) | v;
        bits += 5;
        if bits >= 8 {
            out.push((buf >> (bits - 8)) as u8);
            bits -= 8;
        }
    }
    Some(out)
}

// --- Hashing ----------------------------------------------------------------------------

fn random(n: usize) -> Vec<u8> {
    let mut b = vec![0u8; n];
    getrandom::fill(&mut b).expect("system random numbers");
    b
}

fn hash(text: &str) -> String {
    let salt = SaltString::encode_b64(&random(16)).expect("salt");
    Argon2::default().hash_password(text.as_bytes(), &salt).expect("argon2").to_string()
}

fn matches_hash(text: &str, phc: &str) -> bool {
    PasswordHash::new(phc).is_ok_and(|h| Argon2::default().verify_password(text.as_bytes(), &h).is_ok())
}

/// Recovery codes as people type them: 8 characters, upper case, no dash.
fn normalize_recovery(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect()
}

/// Characters that cannot be mistaken for each other (no 0/O, 1/I/L).
const RECOVERY_ALPHABET: &[u8] = b"23456789ABCDEFGHJKMNPQRSTUVWXYZ";

fn recovery_code() -> String {
    let r = random(8);
    let s: String = r.iter().map(|b| RECOVERY_ALPHABET[*b as usize % RECOVERY_ALPHABET.len()] as char).collect();
    format!("{}-{}", &s[..4], &s[4..])
}

pub fn valid_pin(pin: &str) -> Result<(), String> {
    if pin.len() < PIN_MIN || pin.len() > PIN_MAX || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("The PIN must be {PIN_MIN} to {PIN_MAX} digits."));
    }
    if pin.bytes().all(|b| b == pin.as_bytes()[0]) || "01234567890123".contains(pin) || "98765432109876".contains(pin) {
        return Err("Choose a PIN that is not all one digit or a simple run like 123456.".into());
    }
    Ok(())
}

// --- Setup ------------------------------------------------------------------------------

/// A setup in progress: shown as a QR code, saved once a code is confirmed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct Pairing {
    /// Base32, for typing into the app by hand.
    pub secret: String,
    /// otpauth:// link the QR code holds.
    pub uri: String,
    /// The QR code as an SVG image.
    pub qr_svg: String,
}

pub fn new_pairing(label: &str) -> Pairing {
    let secret = base32(&random(20));
    let label: String = label.chars().filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-').collect();
    let uri = format!(
        "otpauth://totp/Fathom:{}?secret={secret}&issuer=Fathom&algorithm=SHA1&digits=6&period=30",
        label.replace(' ', "%20")
    );
    let qr_svg = qrcode::QrCode::new(uri.as_bytes())
        .map(|q| q.render::<qrcode::render::svg::Color>().min_dimensions(240, 240).quiet_zone(true).build())
        .unwrap_or_default();
    Pairing { secret, uri, qr_svg }
}

/// Check the first code from the app, then make the lock and its recovery
/// codes (returned once, in plain text, for the person to write down).
pub fn finish_setup(pairing_secret: &str, code: &str, pin: &str, now: i64) -> Result<(LockFile, Vec<String>), String> {
    valid_pin(pin)?;
    let key = unbase32(pairing_secret).ok_or("Bad secret")?;
    let code: u32 = code.trim().replace(' ', "").parse().map_err(|_| "Enter the 6-digit code the app shows.".to_string())?;
    if !code_matches(&key, code, now) {
        return Err("That code does not match. Check that the app shows Fathom, then enter the current code.".into());
    }
    LockFile::create(pairing_secret, pin, now)
}

impl LockFile {
    /// A lock for this secret and PIN, with new recovery codes (returned once).
    /// Setup goes through `finish_setup`; the boot test uses this directly.
    pub fn create(secret_b32: &str, pin: &str, now: i64) -> Result<(LockFile, Vec<String>), String> {
        valid_pin(pin)?;
        unbase32(secret_b32).filter(|k| k.len() >= 10).ok_or("Bad secret")?;
        let mut lock = LockFile { version: 1, secret: secret_b32.into(), pin: hash(pin), recovery: Vec::new(), created: now };
        let codes = lock.new_recovery();
        Ok((lock, codes))
    }

    /// Try an entry. A used recovery code is removed (save the file after).
    pub fn check(&mut self, input: &str, now: i64) -> Option<Method> {
        let t = input.trim();
        let digits: String = t.chars().filter(|c| !c.is_whitespace()).collect();
        if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()) {
            if let (Some(key), Ok(code)) = (unbase32(&self.secret), digits.parse::<u32>()) {
                if code_matches(&key, code, now) {
                    return Some(Method::Code);
                }
            }
        }
        if digits.bytes().all(|b| b.is_ascii_digit()) && (PIN_MIN..=PIN_MAX).contains(&digits.len()) && matches_hash(&digits, &self.pin) {
            return Some(Method::Pin);
        }
        let rc = normalize_recovery(t);
        if rc.len() == 8 && !rc.bytes().all(|b| b.is_ascii_digit()) {
            if let Some(i) = self.recovery.iter().position(|h| matches_hash(&rc, h)) {
                self.recovery.remove(i);
                return Some(Method::Recovery);
            }
        }
        None
    }

    pub fn set_pin(&mut self, pin: &str) -> Result<(), String> {
        valid_pin(pin)?;
        self.pin = hash(pin);
        Ok(())
    }

    /// Replace the recovery codes; the new ones are returned once.
    pub fn new_recovery(&mut self) -> Vec<String> {
        let codes: Vec<String> = (0..RECOVERY_CODES).map(|_| recovery_code()).collect();
        self.recovery = codes.iter().map(|c| hash(&normalize_recovery(c))).collect();
        codes
    }
}

/// Seconds to wait after `failures` wrong tries: none for the first three,
/// then 5 s doubling each time, at most 15 minutes.
pub fn delay_after(failures: u32) -> i64 {
    if failures < 3 {
        0
    } else {
        (5i64 << (failures - 3).min(10)).min(900)
    }
}

// --- Files --------------------------------------------------------------------------------

/// What is on disk.
pub enum Saved {
    None,
    Lock(LockFile),
    /// Present but unreadable: stay locked.
    Damaged,
}

pub fn load(dir: &Path) -> Saved {
    let p = dir.join(LOCK_FILE);
    match std::fs::read(&p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::None,
        Err(_) => Saved::Damaged,
        Ok(b) => serde_json::from_slice(&b).map(Saved::Lock).unwrap_or(Saved::Damaged),
    }
}

fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write as _;
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    f.write_all(bytes).and_then(|_| f.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

pub fn save(dir: &Path, lock: &LockFile) -> Result<(), String> {
    write_durable(&dir.join(LOCK_FILE), &serde_json::to_vec_pretty(lock).map_err(|e| e.to_string())?)
}

pub fn remove(dir: &Path) -> Result<(), String> {
    for f in [LOCK_FILE, STATE_FILE] {
        match std::fs::remove_file(dir.join(f)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

pub fn load_state(dir: &Path) -> LockState {
    std::fs::read(dir.join(STATE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save_state(dir: &Path, s: &LockState) {
    let _ = write_durable(&dir.join(STATE_FILE), &serde_json::to_vec_pretty(s).unwrap_or_default());
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Result of one unlock try.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../../app/src/types/generated/")]
pub struct UnlockResult {
    pub ok: bool,
    pub method: Option<Method>,
    /// Seconds to wait before trying again.
    pub wait_secs: u32,
    pub message: Option<String>,
}

/// One unlock try against the lock in `dir`, with the wrong-guess delay.
pub fn try_unlock(dir: &Path, input: &str) -> UnlockResult {
    let now = now();
    let mut st = load_state(dir);
    if st.wait_until > now {
        let w = (st.wait_until - now) as u32;
        return UnlockResult { ok: false, method: None, wait_secs: w, message: Some(format!("Too many wrong tries. Wait {w} seconds.")) };
    }
    let mut lock = match load(dir) {
        Saved::None => return UnlockResult { ok: true, method: None, wait_secs: 0, message: None },
        Saved::Damaged => {
            return UnlockResult { ok: false, method: None, wait_secs: 0, message: Some(damaged_text(dir)) };
        }
        Saved::Lock(l) => l,
    };
    match lock.check(input, now) {
        Some(m) => {
            if m == Method::Recovery {
                let _ = save(dir, &lock);
            }
            st = LockState { failures: 0, wait_until: 0, last_unlock: Some(now), last_method: Some(m.name().into()) };
            save_state(dir, &st);
            let left = lock.recovery.len();
            UnlockResult {
                ok: true,
                method: Some(m),
                wait_secs: 0,
                message: (m == Method::Recovery).then(|| format!("Recovery code used; {left} left. Make new ones on the Security page if you are running low.")),
            }
        }
        None => {
            st.failures += 1;
            let w = delay_after(st.failures);
            st.wait_until = now + w;
            save_state(dir, &st);
            UnlockResult {
                ok: false,
                method: None,
                wait_secs: w as u32,
                message: Some(if w > 0 { format!("That is not right. Wait {w} seconds before trying again.") } else { "That is not right. Try again.".into() }),
            }
        }
    }
}

pub fn damaged_text(dir: &Path) -> String {
    format!(
        "The lock settings in {} cannot be read, so Fathom stays locked. To remove the lock, delete that file on another computer.",
        dir.join(LOCK_FILE).display()
    )
}

/// Where the lock lives on the stick.
pub fn stick_dir() -> PathBuf {
    PathBuf::from("/var/lib/fathom/data/Fathom")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238 appendix B, SHA-1 (8-digit values; the last 6 digits are the 6-digit code).
    #[test]
    fn rfc6238_vectors() {
        let key = b"12345678901234567890";
        for (t, want) in [(59, 94287082u32), (1111111109, 7081804), (1111111111, 14050471), (1234567890, 89005924), (2000000000, 69279037), (20000000000, 65353130)] {
            assert_eq!(totp(key, t), want % 1_000_000, "t={t}");
        }
    }

    #[test]
    fn base32_round_trip() {
        assert_eq!(base32(b"12345678901234567890"), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(unbase32("gezd gnbv gy3t qojq gezd gnbv gy3t qojq").unwrap(), b"12345678901234567890");
        let r = random(20);
        assert_eq!(unbase32(&base32(&r)).unwrap(), r);
    }

    #[test]
    fn clock_offsets_and_steps() {
        let key = b"12345678901234567890";
        let now = 1_800_000_000;
        assert!(code_matches(key, totp(key, now), now));
        assert!(code_matches(key, totp(key, now - 30), now), "one step behind");
        assert!(code_matches(key, totp(key, now + 5 * 3600), now), "clock in local time (UTC−5)");
        assert!(code_matches(key, totp(key, now - 14 * 3600), now));
        assert!(!code_matches(key, totp(key, now + 600), now), "10 minutes off is not a whole hour");
    }

    #[test]
    fn pins() {
        assert!(valid_pin("12345").is_err());
        assert!(valid_pin("1234567890123").is_err());
        assert!(valid_pin("111111").is_err());
        assert!(valid_pin("123456").is_err());
        assert!(valid_pin("654321").is_err());
        assert!(valid_pin("12ab56").is_err());
        assert!(valid_pin("482913").is_ok());
    }

    #[test]
    fn setup_check_and_recovery() {
        let p = new_pairing("Fathom stick");
        assert!(p.uri.starts_with("otpauth://totp/Fathom:Fathom%20stick?secret="));
        assert!(p.qr_svg.contains("<svg"));
        let key = unbase32(&p.secret).unwrap();
        let now = 1_800_000_000;
        assert!(finish_setup(&p.secret, "000000", "482913", now).is_err() || totp(&key, now) == 0);
        let (mut lock, codes) = finish_setup(&p.secret, &format!("{:06}", totp(&key, now)), "482913", now).unwrap();
        assert_eq!(codes.len(), RECOVERY_CODES);
        assert!(!lock.pin.contains("482913"));

        assert_eq!(lock.check(&format!("{:06}", totp(&key, now + 3600)), now), Some(Method::Code));
        assert_eq!(lock.check("482913", now), Some(Method::Pin));
        assert_eq!(lock.check("482914", now), None);
        // Recovery: case and dash do not matter; each works once.
        let c = codes[3].to_lowercase().replace('-', "");
        assert_eq!(lock.check(&c, now), Some(Method::Recovery));
        assert_eq!(lock.check(&c, now), None);
        assert_eq!(lock.recovery.len(), RECOVERY_CODES - 1);
        lock.set_pin("739104").unwrap();
        assert_eq!(lock.check("482913", now), None);
        assert_eq!(lock.check("739104", now), Some(Method::Pin));
    }

    #[test]
    fn delays_grow() {
        assert_eq!([0, 1, 2].map(delay_after), [0, 0, 0]);
        assert_eq!(delay_after(3), 5);
        assert_eq!(delay_after(4), 10);
        assert_eq!(delay_after(30), 900);
    }

    #[test]
    fn files_state_and_damage() {
        let d = tempfile::tempdir().unwrap();
        assert!(try_unlock(d.path(), "x").ok, "no lock: open");
        let p = new_pairing("t");
        let key = unbase32(&p.secret).unwrap();
        let (lock, _) = finish_setup(&p.secret, &format!("{:06}", totp(&key, now())), "482913", now()).unwrap();
        save(d.path(), &lock).unwrap();
        for _ in 0..3 {
            assert!(!try_unlock(d.path(), "000001").ok);
        }
        let r = try_unlock(d.path(), "482913");
        assert!(!r.ok && r.wait_secs > 0, "waiting after three wrong tries: {r:?}");
        // Pretend the wait is over.
        let mut st = load_state(d.path());
        st.wait_until = 0;
        save_state(d.path(), &st);
        let r = try_unlock(d.path(), "482913");
        assert!(r.ok && r.method == Some(Method::Pin));
        assert_eq!(load_state(d.path()).failures, 0);
        std::fs::write(d.path().join(LOCK_FILE), b"{broken").unwrap();
        assert!(matches!(load(d.path()), Saved::Damaged));
        assert!(!try_unlock(d.path(), "482913").ok, "damaged file stays locked");
        remove(d.path()).unwrap();
        assert!(matches!(load(d.path()), Saved::None));
    }
}
