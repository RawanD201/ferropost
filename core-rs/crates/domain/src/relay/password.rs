//! Relay passwords, as they are stored.

use aes::Aes128;
use aes::cipher::block_padding::Pkcs7;
use aes::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};

/// The key relay passwords are encrypted with: the first 16 bytes of the
/// hex option.
pub fn password_key(hex_key: &str) -> Option<[u8; 16]> {
    let bytes = hex::decode(hex_key.trim()).ok()?;
    bytes.get(..16)?.try_into().ok()
}

/// The IV of every stored relay password: changing it would make them
/// unreadable.
const PASSWORD_IV: &[u8; 16] = b"I Love Go Frame!";

/// Encrypts a relay password as it is stored (AES-128-CBC, hex), the format
/// of older installs.
pub fn encrypt_password(key: &[u8; 16], password: &str) -> String {
    let encrypted = cbc::Encryptor::<Aes128>::new(key.into(), PASSWORD_IV.into())
        .encrypt_padded_vec::<Pkcs7>(password.as_bytes());
    hex::encode(encrypted)
}

pub fn decrypt_password(key: &[u8; 16], stored: &str) -> Option<String> {
    if stored.is_empty() {
        return Some(String::new());
    }
    let bytes = hex::decode(stored.trim()).ok()?;
    let plain = cbc::Decryptor::<Aes128>::new(key.into(), PASSWORD_IV.into())
        .decrypt_padded_vec::<Pkcs7>(&bytes)
        .ok()?;
    String::from_utf8(plain).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_keep_the_stored_format() {
        let key = password_key("00112233445566778899aabbccddeeff").expect("key");
        let stored = encrypt_password(&key, "s3cret:pw");
        // `openssl enc -aes-128-cbc` with the same key and IV.
        assert_eq!(stored, "8c6caf6a4eab1b0bb98fe56f06a05c80");
        assert_eq!(
            decrypt_password(&key, &stored).as_deref(),
            Some("s3cret:pw")
        );
        assert_eq!(decrypt_password(&key, "zz"), None);
        assert!(password_key("abcd").is_none());
    }
}
