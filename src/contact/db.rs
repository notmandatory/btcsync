// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::{Contact, decrypt_nsec, encrypt_nsec};
use nostr_sdk::PublicKey;
use nostr_sdk::SecretKey;
use redb::{Database, ReadableTable, TableDefinition, Value};

pub type NPubBytes = [u8; 32];
type NSecEncryptedBytes = Vec<u8>;

const IDENTITY_NSEC_NPUB_TABLE: TableDefinition<NPubBytes, NSecEncryptedBytes> =
    TableDefinition::new("identity_nsec_npub_table");

const CONTACT_NPUB_TABLE: TableDefinition<NPubBytes, Contact> =
    TableDefinition::new("contact_npub_table");

pub(super) struct ContactDb<'db>(&'db Database);

impl<'db> ContactDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(IDENTITY_NSEC_NPUB_TABLE)
                .expect("failed to open identities nsec npub table");
            write_tx
                .open_table(CONTACT_NPUB_TABLE)
                .expect("failed to open contact npub table");
        }
        write_tx.commit().expect("failed to commit transaction");
        ContactDb(db)
    }

    pub fn insert_contact(&self, contact: &Contact) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to create write transaction");
        {
            let mut contact_table = write_tx
                .open_table(CONTACT_NPUB_TABLE)
                .expect("failed to open contact npub table");
            contact_table
                .insert(&contact.npub.to_bytes(), contact)
                .expect("failed to insert contact into contact table");
        }
        write_tx.commit().expect("failed to commit transaction");
    }

    pub fn insert_identity(&self, nsec: &SecretKey, password: &str, contact: &Contact) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to create write transaction");
        {
            let mut identity_table = write_tx
                .open_table(IDENTITY_NSEC_NPUB_TABLE)
                .expect("failed to open identities nsec npub table");

            let enc_nsec = encrypt_nsec(&nsec, password);
            identity_table
                .insert(&contact.npub.to_bytes(), &enc_nsec)
                .expect("failed to insert identity into identity table");

            let mut contact_table = write_tx
                .open_table(CONTACT_NPUB_TABLE)
                .expect("failed to open contact npub table");
            contact_table
                .insert(&contact.npub.to_bytes(), contact)
                .expect("failed to insert contact into contact table");
        }
        write_tx.commit().expect("failed to commit transaction");
    }

    pub fn get_identities(&self) -> Vec<Contact> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");
        let identity_table = read_tx
            .open_table(IDENTITY_NSEC_NPUB_TABLE)
            .expect("failed to open identities nsec npub table");
        let contacts_table = read_tx
            .open_table(CONTACT_NPUB_TABLE)
            .expect("failed to open contact npub table");
        identity_table
            .iter()
            .expect("failed to get identity table iter")
            .map(|i| i.expect("failed to get identity item").0.value())
            .map(|npub| {
                contacts_table
                    .get(npub)
                    .expect("failed to get contact item")
                    .expect("failed to get contact item")
                    .value()
            })
            .collect()
    }

    pub fn get_identity_nsec(&self, npub: &PublicKey, password: &str) -> Option<SecretKey> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");
        let identity_table = read_tx
            .open_table(IDENTITY_NSEC_NPUB_TABLE)
            .expect("failed to open identities nsec npub table");

        identity_table
            .get(npub.to_bytes())
            .expect("failed to get identity item")
            .map(|i| i.value())
            .map(|es| decrypt_nsec(&es, password))
    }

    pub fn get_contact(&self, npub: &PublicKey) -> Option<Contact> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");

        let contacts_table = read_tx
            .open_table(CONTACT_NPUB_TABLE)
            .expect("failed to open contact npub table");
        contacts_table
            .get(npub.to_bytes())
            .expect("failed to get contact")
            .map(|c| c.value())
    }

    pub fn get_contacts(&self) -> Vec<Contact> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");

        let contacts_table = read_tx
            .open_table(CONTACT_NPUB_TABLE)
            .expect("failed to open contact npub table");
        contacts_table
            .iter()
            .expect("failed to get contact table iter")
            .map(|c| c.expect("failed to get identity item").1.value())
            .collect()
    }
}

impl Value for Contact {
    type SelfType<'a> = Contact;
    type AsBytes<'a> = Vec<u8>;

    fn fixed_width() -> Option<usize> {
        None
    }

    fn from_bytes<'a>(value_bytes: &'a [u8]) -> Self::SelfType<'a>
    where
        Self: 'a,
    {
        ciborium::from_reader(value_bytes).expect("Failed to deserialize value")
    }

    fn as_bytes<'a, 'b: 'a>(value: &'a Self::SelfType<'b>) -> Self::AsBytes<'a>
    where
        Self: 'b,
    {
        let mut serialized = Vec::<u8>::new();
        ciborium::into_writer(value, &mut serialized).expect("Failed to serialize value");
        serialized
    }

    fn type_name() -> redb::TypeName {
        redb::TypeName::new(stringify!(Contact))
    }
}
