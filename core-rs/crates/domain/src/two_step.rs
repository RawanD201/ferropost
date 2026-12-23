//! Codes of authenticator apps (TOTP, RFC 6238, with what every app assumes:
//! SHA-1, six digits, 30 seconds) and recovery codes.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha256};

const STEP_SECS: i64 = 30;
/// Steps a phone's clock may be off.
const SKEW: i64 = 1;
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

/// Length of a secret before encoding (160 bits, as RFC 4226 advises).
pub const SECRET_BYTES: usize = 20;
/// Recovery codes given out at once, and the random bytes of each.
pub const RECOVERY_CODES: usize = 10;
pub const RECOVERY_BYTES: usize = 10;

/// Base32 without padding.
pub fn base32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let (mut buffer, mut bits) = (0_u32, 0);
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(BASE32[(buffer >> bits) as usize & 31]));
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        out.push(char::from(BASE32[(buffer << (5 - bits)) as usize & 31]));
    }
    out
}

fn from_base32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut buffer, mut bits) = (0_u32, 0);
    for c in text.bytes() {
        let value = BASE32.iter().position(|b| *b == c.to_ascii_uppercase())?;
        buffer = (buffer << 5) | value as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn code_at(key: &[u8], step: i64) -> u32 {
    let mut mac = Hmac::<Sha1>::new_from_slice(key).expect("any key length");
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let at = usize::from(digest[19] & 15);
    let word = [digest[at], digest[at + 1], digest[at + 2], digest[at + 3]];
    (u32::from_be_bytes(word) & 0x7fff_ffff) % 1_000_000
}

/// The code an app shows at `now`.
pub fn code(secret: &str, now: i64) -> Option<String> {
    let key = from_base32(secret)?;
    Some(format!("{:06}", code_at(&key, now / STEP_SECS)))
}

/// The time step `given` is the code of, near `now` and after `last_step`
/// (each code works once).
pub fn matching_step(secret: &str, given: &str, now: i64, last_step: i64) -> Option<i64> {
    if given.len() != 6 || !given.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let given: u32 = given.parse().ok()?;
    let key = from_base32(secret)?;
    let current = now / STEP_SECS;
    (current - SKEW..=current + SKEW)
        .filter(|step| *step > last_step)
        .find(|step| code_at(&key, *step) == given)
}

/// A code as typed: apps show `123 456`, recovery codes have dashes.
pub fn cleaned(code: &str) -> String {
    code.chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase()
}

/// A recovery code to write down: `ABCD-EFGH-IJKL-MNOP`.
pub fn recovery_code(random: &[u8; RECOVERY_BYTES]) -> String {
    let code = base32(random);
    code.as_bytes()
        .chunks(4)
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// How a recovery code is stored. They are random, so a plain hash is enough.
pub fn recovery_hash(code: &str) -> String {
    hex::encode(Sha256::digest(cleaned(code).as_bytes()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_of_rfc_6238() {
        let secret = base32(b"12345678901234567890");
        assert_eq!(secret, "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        for (now, wanted) in [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code(&secret, now).as_deref(), Some(wanted), "{now}");
        }
    }

    #[test]
    fn a_code_works_once_and_near_its_time() {
        let secret = base32(b"12345678901234567890");
        let step = matching_step(&secret, "005924", 1_234_567_890, 0).expect("matches");
        assert_eq!(step, 1_234_567_890 / 30);
        assert_eq!(matching_step(&secret, "005924", 1_234_567_890, step), None);
        assert!(matching_step(&secret, "005924", 1_234_567_920, 0).is_some());
        assert!(matching_step(&secret, "005924", 1_234_567_980, 0).is_none());
        for bad in ["", "5924", "0059240", "00592a", "+05924"] {
            assert_eq!(matching_step(&secret, bad, 1_234_567_890, 0), None);
        }
    }

    #[test]
    fn base32_and_recovery_codes() {
        assert_eq!(base32(b"f"), "MY");
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(from_base32("mzxw6ytboi").as_deref(), Some(&b"foobar"[..]));
        assert_eq!(from_base32("1"), None);
        let code = recovery_code(b"0123456789");
        assert_eq!(code, "GAYT-EMZU-GU3D-OOBZ");
        assert_eq!(recovery_hash(&code), recovery_hash(" gayt emzu gu3d-oobz "));
    }
}
