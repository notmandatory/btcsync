// Copyright (c) 2025 BTCSync Contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

use super::types::Contact;
use super::{decrypt_nsec, encrypt_nsec};
use crate::account::types::AccountId;
use nostr_sdk::SecretKey;
use nostr_sdk::{Event, EventId, PublicKey};
use redb::{Database, MultimapTableDefinition, ReadableTable, TableDefinition, WriteTransaction};
use redb_derive::RedbSerdeValue;
use serde::{Deserialize, Serialize};

pub type NPubBytes = [u8; 32];
type NSecEncryptedBytes = Vec<u8>;

const IDENTITY_NPUB_NSEC_TABLE: TableDefinition<NPubBytes, NSecEncryptedBytes> =
    TableDefinition::new("identity_npub_nsec_table");

const CONTACT_NPUB_TABLE: TableDefinition<NPubBytes, Contact> =
    TableDefinition::new("contact_npub_table");

const CONTACT_ACCOUNTS_TABLE: MultimapTableDefinition<NPubBytes, AccountId> =
    MultimapTableDefinition::new("contact_accounts_table");

// nostr event id -> event
const NOSTR_EVENT_ID_TABLE: TableDefinition<[u8; 32], EventValue> =
    TableDefinition::new("nostr_event_table");

pub(super) struct ContactDb<'db>(&'db Database);

impl<'db> ContactDb<'db> {
    pub fn new(db: &'db Database) -> Self {
        // init empty tables so lookups don't fail
        let write_tx = db.begin_write().expect("failed to begin write transaction");
        {
            write_tx
                .open_table(IDENTITY_NPUB_NSEC_TABLE)
                .expect("failed to open identities nsec npub table");
            write_tx
                .open_table(CONTACT_NPUB_TABLE)
                .expect("failed to open contact npub table");
            write_tx
                .open_multimap_table(CONTACT_ACCOUNTS_TABLE)
                .expect("failed to open contact accounts table");
            write_tx
                .open_table(NOSTR_EVENT_ID_TABLE)
                .expect("failed to open nostr event id table for write");
        }
        write_tx.commit().expect("failed to commit transaction");
        ContactDb(db)
    }

    pub fn insert_contact(&self, contact: &Contact) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to create write transaction");
        self.insert_contact_with_tx(&write_tx, contact);
        write_tx.commit().expect("failed to commit transaction");
    }

    fn insert_contact_with_tx(&self, write_tx: &WriteTransaction, contact: &Contact) {
        let mut contact_table = write_tx
            .open_table(CONTACT_NPUB_TABLE)
            .expect("failed to open contact npub table");
        let _found_contact = contact_table
            .insert(&contact.npub().to_bytes(), contact)
            .expect("failed to insert contact into contact table");
    }

    pub fn insert_identity(&self, nsec: &SecretKey, password: &str, contact: &Contact) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to create write transaction");
        {
            let mut identity_table = write_tx
                .open_table(IDENTITY_NPUB_NSEC_TABLE)
                .expect("failed to open identities nsec npub table");
            let enc_nsec = encrypt_nsec(nsec, password);
            identity_table
                .insert(&contact.npub().to_bytes(), &enc_nsec)
                .expect("failed to insert identity into identity table");
        }
        self.insert_contact_with_tx(&write_tx, contact);
        write_tx.commit().expect("failed to commit transaction");
    }

    pub fn get_identities(&self) -> Vec<Contact> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");
        let identity_table = read_tx
            .open_table(IDENTITY_NPUB_NSEC_TABLE)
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
            .open_table(IDENTITY_NPUB_NSEC_TABLE)
            .expect("failed to open identities nsec npub table");

        identity_table
            .get(npub.to_bytes())
            .expect("failed to get identity item")
            .map(|i| i.value())
            .and_then(|es| decrypt_nsec(&es, password))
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

    pub fn get_account_ids(&self, npub: &PublicKey) -> Vec<AccountId> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to create read transaction");
        let contact_accounts_table = read_tx
            .open_multimap_table(CONTACT_ACCOUNTS_TABLE)
            .expect("failed to open contact accounts table");
        contact_accounts_table
            .get(npub.to_bytes())
            .expect("failed to get contact accounts")
            .map(|mmv| mmv.expect("failed to get contact account value").value())
            .collect::<Vec<AccountId>>()
    }

    pub fn set_account_ids(&self, npub: &PublicKey, account_ids: Vec<AccountId>) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to create write transaction");
        {
            let mut contact_accounts_table = write_tx
                .open_multimap_table(CONTACT_ACCOUNTS_TABLE)
                .expect("failed to open contact accounts table");
            contact_accounts_table
                .remove_all(npub.to_bytes())
                .expect("failed to remove contact account ids");
            account_ids.iter().for_each(|account_id| {
                contact_accounts_table
                    .insert(npub.to_bytes(), account_id)
                    .expect("failed to insert contact account id");
            });
        }
        write_tx
            .commit()
            .expect("failed to commit write transaction");
    }

    // insert new nostr event, should never modify existing event
    pub(super) fn insert_event(&self, event: &Event) {
        let write_tx = self
            .0
            .begin_write()
            .expect("failed to begin write transaction");
        {
            let event_id = event.id.to_bytes();
            let mut event_id_table = write_tx
                .open_table(NOSTR_EVENT_ID_TABLE)
                .expect("failed to open event id table");
            let found = event_id_table
                .insert(&event_id, EventValue(event.clone()))
                .expect("failed to insert event")
                .map(|e| e.value());
            // verify found event and inserted event match
            if let Some(found_event) = &found {
                assert_eq!(
                    &found_event.0, event,
                    "event already exists with different data"
                );
            }
        }
        write_tx
            .commit()
            .expect("failed to commit new invoice transaction");
    }

    pub(super) fn get_event(&self, event_id: EventId) -> Option<Event> {
        let read_tx = self
            .0
            .begin_read()
            .expect("failed to begin read transaction");
        let event_id_table = read_tx
            .open_table(NOSTR_EVENT_ID_TABLE)
            .expect("failed to open event id table");
        event_id_table
            .get(event_id.to_bytes())
            .expect("failed to get event id")
            .map(|e| e.value().0)
    }
}

#[derive(Debug, Serialize, Deserialize, RedbSerdeValue, PartialEq, Eq, Clone)]
struct EventValue(Event);
