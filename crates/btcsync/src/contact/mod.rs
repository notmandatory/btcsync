// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

pub mod cli;
pub mod db;
pub mod types;

use crate::contact::db::ContactDb;
use crate::contact::types::{Contact, ContactAccounts};
use aes_gcm_siv::aead::Aead;
use aes_gcm_siv::{Aes256GcmSiv, Key, KeyInit, Nonce};
use hmac::Hmac;
use nostr_sdk::secp256k1::rand;
use nostr_sdk::secp256k1::rand::Rng;
use nostr_sdk::{Keys, PublicKey, SecretKey};
use pbkdf2::pbkdf2;
use redb::Database;
use sha2::Sha256;
use std::num::NonZeroU32;
use std::sync::Arc;

pub(super) struct ContactService(ContactDb);

impl ContactService {
    pub fn new(db: Arc<Database>) -> Self {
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

    pub fn get_account_ids(&self, npub: &PublicKey) -> ContactAccounts {
        self.0.get_account_ids(npub).unwrap_or_default()
    }

    pub fn set_account_ids(&self, npub: &PublicKey, account_ids: ContactAccounts) {
        self.0.insert_account_ids(npub, account_ids);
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
    pbkdf2::<Hmac<Sha256>>(password.as_bytes(), salt, iterations.get(), &mut key).unwrap();

    // Decrypt the secret key
    let cipher = Aes256GcmSiv::new(Key::<Aes256GcmSiv>::from_slice(&key));
    let decrypted_key = cipher.decrypt(Nonce::from_slice(nonce), encrypted_key).ok();

    // Convert bytes back to SecretKey
    decrypted_key.and_then(|k| SecretKey::from_slice(&k).ok())
}

#[cfg(test)]
mod test {
    use crate::contact::{decrypt_nsec, encrypt_nsec};
    use nostr_sdk::{Keys, ToBech32};

    #[test]
    fn test_encrypt_decrypt_nsec() {
        let keys = Keys::generate();
        let nsec = keys.secret_key();
        let password = "test_password";
        let nsec_enc = encrypt_nsec(nsec, password);
        let recovered_nsec = decrypt_nsec(&nsec_enc, password).unwrap();
        dbg!(recovered_nsec.to_bech32().unwrap());
        let recovered_keys = Keys::new(recovered_nsec);
        assert_eq!(recovered_keys.secret_key(), nsec);

        let npub = recovered_keys.public_key();
        dbg!(&npub.to_bech32().unwrap());
    }
}
