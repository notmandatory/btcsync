// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod db;

use aes_gcm_siv::aead::Aead;
use aes_gcm_siv::{Aes256GcmSiv, Key, KeyInit, Nonce};
use hmac::Hmac;
use nostr_sdk::secp256k1::rand;
use nostr_sdk::secp256k1::rand::Rng;
use nostr_sdk::{PublicKey, SecretKey, ToBech32};
use pbkdf2::pbkdf2;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct Contact {
    /// Public nostr public key.
    npub: PublicKey,
    /// Public display name.
    display_name: Option<String>,
    /// Public NIP-05 name.
    nostr_nip05: Option<String>,
    /// Public relays.
    relays: Vec<String>,
    /// Private name.
    name: String,
    /// Private email addresses.
    emails: Vec<(String, String)>,
    /// Private phone numbers, eg. business, home.
    phones: Vec<(String, String)>,
    /// Private physical addresses, eg. billing, shipping, home.
    addresses: Vec<(String, String)>,
    /// Private app ids, eg. signal, discord, twitter.
    app_ids: Vec<(String, String)>,
}

impl Contact {
    pub fn new(npub: PublicKey, name: String) -> Self {
        Self {
            npub,
            display_name: None,
            nostr_nip05: None,
            relays: vec![],
            name,
            emails: vec![],
            phones: vec![],
            addresses: vec![],
            app_ids: vec![],
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn npub(&self) -> PublicKey {
        self.npub.clone()
    }

    pub fn relays(&self) -> &[String] {
        &self.relays
    }

    pub fn add_relays(&mut self, relays: Vec<String>) {
        self.relays.extend(relays);
    }

    pub fn remove_relays(&mut self, relays: Vec<String>) {
        self.relays.retain(|r| !relays.contains(r));
    }

    pub fn summary(&self) {
        println!(
            "{}, Name: {}",
            self.npub
                .to_bech32()
                .expect("could not convert npub to bech32"),
            self.name,
        )
    }
}

#[derive(Debug)]
pub struct ContactName(pub Contact);
impl Display for ContactName {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0.name())
    }
}

pub fn encrypt_nsec(nsec: &SecretKey, password: &str) -> Vec<u8> {
    // Generate a random salt
    let mut salt = [0u8; 16];
    rand::thread_rng().fill(&mut salt);

    // Derive a key from the password
    let mut key = [0u8; 32]; // AES-256 requires a 32-byte key
    let iterations = NonZeroU32::new(100_000).expect("Iteration count must be non-zero");
    pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, iterations.get(), &mut key).unwrap();

    // Generate a random nonce (12 bytes for GCM)
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill(&mut nonce);

    // Encrypt the secret key
    let cipher = Aes256GcmSiv::new(Key::<Aes256GcmSiv>::from_slice(&key));
    let mut buffer = nsec.secret_bytes().to_vec();
    let encrypted_data = cipher
        .encrypt(Nonce::from_slice(&nonce), buffer.as_ref())
        .expect("Encryption failed");

    // Combine salt, nonce, and encrypted data
    let mut result = Vec::new();
    result.extend_from_slice(&salt);
    result.extend_from_slice(&nonce);
    result.extend_from_slice(&encrypted_data);
    result
}

pub fn decrypt_nsec(encrypted_nsec: &[u8], password: &str) -> SecretKey {
    // Extract salt, nonce, and encrypted key
    let salt = &encrypted_nsec[0..16];
    let nonce = &encrypted_nsec[16..28];
    let encrypted_key = &encrypted_nsec[28..];

    // Derive a key from the password
    let mut key = [0u8; 32]; // AES-256 requires a 32-byte key
    let iterations = NonZeroU32::new(100_000).expect("Iteration count must be non-zero");
    pbkdf2::<Hmac<Sha256>>(password.as_bytes(), &salt, iterations.get(), &mut key).unwrap();

    // Decrypt the secret key
    let cipher = Aes256GcmSiv::new(Key::<Aes256GcmSiv>::from_slice(&key));
    let decrypted_key = cipher
        .decrypt(Nonce::from_slice(nonce), encrypted_key)
        .expect("Decryption failed");

    // Convert bytes back to SecretKey
    SecretKey::from_slice(&decrypted_key).unwrap()
}

#[cfg(test)]
pub mod test {
    use crate::contact::{decrypt_nsec, encrypt_nsec};
    use nostr_sdk::{Keys, ToBech32};

    #[test]
    fn test_encrypt_decrypt_nsec() {
        let keys = Keys::generate();
        let nsec = keys.secret_key();
        let password = "test_password";
        let nsec_enc = encrypt_nsec(&nsec, password);
        let recovered_nsec = decrypt_nsec(&nsec_enc, password);
        dbg!(recovered_nsec.to_bech32().unwrap());
        let recovered_keys = Keys::new(recovered_nsec);
        assert_eq!(recovered_keys.secret_key(), nsec);

        let npub = recovered_keys.public_key();
        dbg!(&npub.to_bech32().unwrap());
    }
}
