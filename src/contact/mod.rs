// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod db;

use crate::contact::db::ContactDb;
use aes_gcm_siv::aead::Aead;
use aes_gcm_siv::{Aes256GcmSiv, Key, KeyInit, Nonce};
use hmac::Hmac;
use nostr_sdk::secp256k1::rand;
use nostr_sdk::secp256k1::rand::Rng;
use nostr_sdk::{Keys, PublicKey, SecretKey, ToBech32};
use pbkdf2::pbkdf2;
use redb::Database;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::fmt::{Display, Formatter};
use std::num::NonZeroU32;

pub(super) struct ContactService<'db>(ContactDb<'db>);

impl<'db> ContactService<'db> {
    pub fn new(db: &'db Database) -> Self {
        ContactService(ContactDb::new(db))
    }

    pub fn get_identities(&self) -> Vec<Contact> {
        self.0.get_identities()
    }

    pub fn get_identity_nsec(&self, npub: &PublicKey, password: &str) -> Option<SecretKey> {
        self.0.get_identity_nsec(npub, password)
    }

    pub fn insert_identity(&self, nsec: &SecretKey, password: &str, contact: &Contact) {
        self.0.insert_identity(nsec, password, contact);
    }

    pub fn insert_contact(&self, contact: &Contact) {
        self.0.insert_contact(contact);
    }

    pub fn get_contact(&self, npub: &PublicKey) -> Option<Contact> {
        self.0.get_contact(npub)
    }

    pub fn get_contacts(&self) -> Vec<Contact> {
        self.0.get_contacts()
    }

    pub async fn nostr_client(&self, id: &Contact, password: String) -> nostr_sdk::Client {
        let nsec = self
            .get_identity_nsec(&id.npub(), &password)
            .expect("missing nsec for identity");
        let keys = Keys::new(nsec);
        let client = nostr_sdk::Client::new(keys);
        for relay in id.relays() {
            client.add_relay(relay).await.expect("failed to add relay");
        }
        client.connect().await;
        client
    }

    pub fn insert_event(&self, event: &nostr_sdk::Event) {
        self.0.insert_event(event);
    }

    pub fn get_event(&self, event_id: nostr_sdk::EventId) -> Option<nostr_sdk::Event> {
        self.0.get_event(event_id)
    }
}

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub struct Contact {
    /// Nostr public key.
    npub: PublicKey,
    /// Display name.
    display_name: Option<String>,
    /// NIP-05 name.
    nostr_nip05: Option<String>,
    /// Nostr relays.
    relays: Vec<String>,
    /// Physical addresses, eg. general, billing, shipping, etc.
    addresses: Vec<(ContactPurpose, String)>,
    /// App ids, eg. phone, email, signal, etc.
    app_ids: Vec<(ContactApp, ContactPurpose, String)>,
}

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum ContactPurpose {
    Billing,
    General,
    Shipping,
    Custom(String),
}

#[derive(Serialize, Deserialize, Debug, PartialOrd, Ord, PartialEq, Eq, Clone)]
pub enum ContactApp {
    Email,
    Phone,
    Custom(String),
}

impl Contact {
    pub fn new(npub: PublicKey, display_name: Option<String>) -> Self {
        Self {
            npub,
            display_name,
            nostr_nip05: None,
            relays: vec![],
            addresses: vec![],
            app_ids: vec![],
        }
    }

    pub fn name(&self) -> String {
        if self.display_name.is_some() {
            self.display_name.as_ref().unwrap().to_string()
        } else if self.nostr_nip05.is_some() {
            self.nostr_nip05.as_ref().unwrap().to_string()
        } else {
            self.npub
                .to_bech32()
                .expect("unable to convert npub to bech32")
        }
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
            self.name(),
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

fn encrypt_nsec(nsec: &SecretKey, password: &str) -> Vec<u8> {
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
    let buffer = nsec.secret_bytes().to_vec();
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

fn decrypt_nsec(encrypted_nsec: &[u8], password: &str) -> Option<SecretKey> {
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
    let decrypted_key = cipher.decrypt(Nonce::from_slice(nonce), encrypted_key).ok();

    // Convert bytes back to SecretKey
    decrypted_key
        .map(|k| SecretKey::from_slice(&k).ok())
        .flatten()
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
        let recovered_nsec = decrypt_nsec(&nsec_enc, password).unwrap();
        dbg!(recovered_nsec.to_bech32().unwrap());
        let recovered_keys = Keys::new(recovered_nsec);
        assert_eq!(recovered_keys.secret_key(), nsec);

        let npub = recovered_keys.public_key();
        dbg!(&npub.to_bech32().unwrap());
    }
}
