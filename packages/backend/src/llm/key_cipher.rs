//! Encryption of the API keys users store (XChaCha20-Poly1305).
//!
//! The encryption key is the SHA-256 of a domain label and `llm.key_secret`, so the secret must
//! be random, not a password (the configuration generates one). Every key gets a fresh random
//! 24-byte nonce; the user id and the provider kind are authenticated as associated data, so a
//! stored value copied to another user or kind does not decrypt.

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use rand::Rng;
use sha2::{Digest, Sha256};

use super::Error;

/// Separates this use of the secret from any other.
const KEY_LABEL: &[u8] = b"macworp llm user key v1";

/// Length of an XChaCha20 nonce in bytes.
const NONCE_LENGTH: usize = 24;

/// Encrypts and decrypts stored API keys.
pub struct KeyCipher {
    /// The cipher with the derived key
    cipher: XChaCha20Poly1305,
}

/// An encrypted API key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sealed {
    /// The nonce used
    pub nonce: Vec<u8>,
    /// The encrypted key including its authentication tag
    pub ciphertext: Vec<u8>,
}

impl KeyCipher {
    /// Creates the cipher for a secret.
    ///
    /// # Arguments
    /// * `secret` - `llm.key_secret`; at least 32 bytes of randomness
    ///
    /// # Errors
    /// [`Error::NotConfigured`] when the secret is too short.
    pub fn new(secret: &str) -> Result<Self, Error> {
        if secret.len() < 32 {
            return Err(Error::NotConfigured(
                "llm.key_secret must be at least 32 bytes long".to_string(),
            ));
        }
        let mut hasher = Sha256::new();
        hasher.update(KEY_LABEL);
        hasher.update(secret.as_bytes());
        let key = hasher.finalize();
        let cipher = XChaCha20Poly1305::new_from_slice(&key)
            .map_err(|_| Error::NotConfigured("the derived key has a wrong length".to_string()))?;
        Ok(Self { cipher })
    }

    /// The associated data that ties a ciphertext to its owner.
    ///
    /// # Arguments
    /// * `user_id` - the user the key belongs to
    /// * `kind` - the provider kind's name
    fn associated_data(user_id: i64, kind: &str) -> Vec<u8> {
        format!("user:{user_id};kind:{kind}").into_bytes()
    }

    /// Encrypts an API key.
    ///
    /// # Arguments
    /// * `user_id` - the user the key belongs to
    /// * `kind` - the provider kind's name
    /// * `api_key` - the key in clear
    pub fn seal(&self, user_id: i64, kind: &str, api_key: &str) -> Result<Sealed, Error> {
        let mut nonce = [0u8; NONCE_LENGTH];
        rand::rng().fill_bytes(&mut nonce);
        let ciphertext = self
            .cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: api_key.as_bytes(),
                    aad: &Self::associated_data(user_id, kind),
                },
            )
            .map_err(|_| Error::StoredKeyUnreadable)?;
        Ok(Sealed {
            nonce: nonce.to_vec(),
            ciphertext,
        })
    }

    /// Decrypts a stored API key.
    ///
    /// # Arguments
    /// * `user_id` - the user the key belongs to
    /// * `kind` - the provider kind's name
    /// * `sealed` - what [`Self::seal`] returned
    ///
    /// # Errors
    /// [`Error::StoredKeyUnreadable`] when the secret changed, the value was altered or it
    /// belongs to another user or kind.
    pub fn open(&self, user_id: i64, kind: &str, sealed: &Sealed) -> Result<String, Error> {
        let nonce =
            XNonce::try_from(sealed.nonce.as_slice()).map_err(|_| Error::StoredKeyUnreadable)?;
        let plain = self
            .cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: &sealed.ciphertext,
                    aad: &Self::associated_data(user_id, kind),
                },
            )
            .map_err(|_| Error::StoredKeyUnreadable)?;
        String::from_utf8(plain).map_err(|_| Error::StoredKeyUnreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A secret for the tests.
    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    /// What was sealed opens again, and the ciphertext does not contain the key.
    #[test]
    fn round_trip() {
        let cipher = KeyCipher::new(SECRET).unwrap();
        let sealed = cipher.seal(7, "openai", "sk-secret-key").unwrap();
        assert!(!String::from_utf8_lossy(&sealed.ciphertext).contains("sk-secret"));
        assert_eq!(cipher.open(7, "openai", &sealed).unwrap(), "sk-secret-key");
    }

    /// Two encryptions of the same key differ (fresh nonce).
    #[test]
    fn nonces_are_fresh() {
        let cipher = KeyCipher::new(SECRET).unwrap();
        let first = cipher.seal(7, "openai", "k").unwrap();
        let second = cipher.seal(7, "openai", "k").unwrap();
        assert_ne!(first.nonce, second.nonce);
        assert_ne!(first.ciphertext, second.ciphertext);
    }

    /// Another secret, user, kind, altered ciphertext or a wrong nonce length do not decrypt.
    #[test]
    fn tampering_and_mix_ups_are_refused() {
        let cipher = KeyCipher::new(SECRET).unwrap();
        let sealed = cipher.seal(7, "openai", "sk-secret-key").unwrap();
        let other = KeyCipher::new("fedcba9876543210fedcba9876543210").unwrap();
        assert_eq!(
            other.open(7, "openai", &sealed),
            Err(Error::StoredKeyUnreadable)
        );
        assert_eq!(
            cipher.open(8, "openai", &sealed),
            Err(Error::StoredKeyUnreadable)
        );
        assert_eq!(
            cipher.open(7, "anthropic", &sealed),
            Err(Error::StoredKeyUnreadable)
        );
        let mut altered = sealed.clone();
        altered.ciphertext[0] ^= 1;
        assert_eq!(
            cipher.open(7, "openai", &altered),
            Err(Error::StoredKeyUnreadable)
        );
        let mut short = sealed;
        short.nonce.pop();
        assert_eq!(
            cipher.open(7, "openai", &short),
            Err(Error::StoredKeyUnreadable)
        );
    }

    /// A short secret is refused.
    #[test]
    fn short_secret_is_refused() {
        assert!(KeyCipher::new("short").is_err());
    }
}
