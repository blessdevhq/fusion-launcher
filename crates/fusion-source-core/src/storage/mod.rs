use std::path::Path;

use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};

pub struct RepositoryStore {
    pub(crate) conn: Connection,
}

mod config;
pub mod fusion_source;
mod migrations;

pub use fusion_source::LocalSourceBinding;

#[cfg(test)]
mod tests {
    use super::RepositoryStore;

    #[test]
    fn opens_store_and_round_trips_config() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("fusion.db");
        let store = RepositoryStore::open(&db).unwrap();
        assert_eq!(store.get_config("library_root").unwrap(), None);
        store.set_config("library_root", "D:\\Fusion").unwrap();
        assert_eq!(
            store.get_config("library_root").unwrap().as_deref(),
            Some("D:\\Fusion")
        );
        store.set_config("library_root", "E:\\Fusion").unwrap();
        assert_eq!(
            store.get_config("library_root").unwrap().as_deref(),
            Some("E:\\Fusion")
        );
    }
}
