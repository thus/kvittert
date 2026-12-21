//! Seals sign-ins under way, which their browsers keep.

use std::fmt;

use ring::{
    aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    hkdf::{HKDF_SHA256, Salt},
    rand::{SecureRandom, SystemRandom},
};

pub(crate) struct Seal {
    key: LessSafeKey,
    random: SystemRandom,
}

impl fmt::Debug for Seal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Seal([redacted])")
    }
}

impl Seal {
    /// With a key made of `secret`, for the application `app`.
    pub(crate) fn new(app: &str, secret: &[u8]) -> Self {
        let key = Salt::new(HKDF_SHA256, app.as_bytes())
            .extract(secret)
            .expand(&[b"login sealing"], &CHACHA20_POLY1305)
            .map(UnboundKey::from)
            .expect("HKDF gives a key of this length");
        Self {
            key: LessSafeKey::new(key),
            random: SystemRandom::new(),
        }
    }

    /// A random nonce, then what is sealed with it. Random nonces of 96
    /// bits are safe for far more than a server ever seals.
    pub(crate) fn seal(&self, plain: &[u8]) -> Vec<u8> {
        let mut nonce = [0; NONCE_LEN];
        self.random
            .fill(&mut nonce)
            .expect("the system has randomness");
        let mut sealed = plain.to_vec();
        self.key
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::empty(),
                &mut sealed,
            )
            .expect("what is sealed is not too large");
        [&nonce[..], &sealed].concat()
    }

    pub(crate) fn open(&self, sealed: &[u8]) -> Option<Vec<u8>> {
        let (nonce, sealed) = sealed.split_at_checked(NONCE_LEN)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
        let mut plain = sealed.to_vec();
        let length = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut plain)
            .ok()?
            .len();
        plain.truncate(length);
        Some(plain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_sealed_opens_with_its_key_alone() {
        let seal = Seal::new("app", b"secret");
        let sealed = seal.seal(b"plain");
        assert_eq!(seal.open(&sealed).as_deref(), Some(&b"plain"[..]));
        assert_eq!(Seal::new("app", b"other").open(&sealed), None);
        assert_eq!(Seal::new("other", b"secret").open(&sealed), None);
        let mut tampered = sealed.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(seal.open(&tampered), None);
        assert_eq!(seal.open(&sealed[..5]), None);
        // Each time with another nonce.
        assert_ne!(seal.seal(b"plain"), sealed);
    }
}
