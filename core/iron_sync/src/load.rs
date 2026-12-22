use crate::{Event, Session, SyncError};
use iron_document::{ScopeId, Store, Transaction};
use serde::Deserialize;
use serde_json::value::RawValue;

#[derive(Deserialize)]
struct Load<'a> {
    id: String,
    snapshot_version: u64,
    head_version: u64,
    #[serde(borrow)]
    snapshot: &'a RawValue,
    log: Vec<Transaction>,
}

fn replay(store: &mut Store, transactions: &[Transaction]) -> Result<(), SyncError> {
    for tx in transactions {
        let after = store.authored().version().0;
        let got = tx.version.0;
        if after.checked_add(1) != Some(got) {
            return Err(SyncError::Gap { after, got });
        }
        let applied = store.replay(tx).map_err(|_| SyncError::Protocol(format!("invalid transaction at version {got}")))?;
        if applied.version != tx.version {
            return Err(SyncError::Protocol(format!("replay did not reach version {got}")));
        }
    }
    Ok(())
}

impl Session {
    /// Consume a fresh connection after hello. Only replace the editor's store
    /// and session together on success; a failed candidate is discarded.
    pub fn open_scope(mut self, expected: ScopeId, body: &str) -> Result<(Self, Store), SyncError> {
        let client = self.client().ok_or_else(|| SyncError::Protocol("load before hello".into()))?;
        let load: Load<'_> = serde_json::from_str(body).map_err(|_| SyncError::Protocol("invalid scope response".into()))?;
        let mut store = Store::load(load.snapshot.get()).map_err(|_| SyncError::Protocol("invalid scope snapshot".into()))?;
        if load.id != expected.to_string() || store.scope() != Some(expected) {
            return Err(SyncError::Protocol("scope identity mismatch".into()));
        }
        if store.authored().version().0 != load.snapshot_version {
            return Err(SyncError::Protocol("snapshot version mismatch".into()));
        }
        replay(&mut store, &load.log)?;
        if store.authored().version().0 != load.head_version {
            return Err(SyncError::Protocol("log does not reach head".into()));
        }
        for event in self.loaded(load.head_version)? {
            let Event::Remote { txs, .. } = event else {
                return Err(SyncError::Protocol("unexpected event during load".into()));
            };
            replay(&mut store, &txs)?;
        }
        store.clear_history();
        store.set_client(client);
        Ok((self, store))
    }
}
