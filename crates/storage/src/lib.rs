use rusqlite::{params, Connection, Result};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};

pub const LOCAL_WORKSPACE: &str = "00000000-0000-4000-8000-000000000001";
#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub locale: String,
    pub theme: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            locale: "ru".into(),
            theme: "system".into(),
        }
    }
}
#[derive(Debug)]
pub struct CacheEntry {
    pub response: String,
    pub source: String,
    pub fetched_at: i64,
    pub expires_at: i64,
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
}
impl Store {
    pub fn initialize(path: &Path) -> Result<Self> {
        let store = Self { path: path.into() };
        let mut connection = store.connection()?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        let tx = connection.transaction()?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            tx.execute_batch(include_str!("../migrations/0001.sql"))?;
            tx.pragma_update(None, "user_version", 1)?;
        }
        if version <= 1 {
            tx.execute_batch(include_str!("../migrations/0002.sql"))?;
            tx.pragma_update(None, "user_version", 2)?;
        } else if version != 2 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        // Jobs do not restart after a crash. Preserve the persisted input snapshot.
        tx.execute("UPDATE jobs SET state='interrupted', updated_at=CURRENT_TIMESTAMP WHERE state IN ('running','cancelling')", [])?;
        tx.commit()?;
        Ok(store)
    }
    fn connection(&self) -> Result<Connection> {
        let c = Connection::open(&self.path)?;
        c.busy_timeout(Duration::from_secs(3))?;
        c.pragma_update(None, "foreign_keys", true)?;
        Ok(c)
    }
    pub fn save_job(&self, id: &str, state: &str, snapshot: &str) -> Result<()> {
        self.connection()?.execute(
            "INSERT INTO jobs(id,workspace_id,type,state,snapshot_json) VALUES (?1,?2,'tcp_scan',?3,?4)
             ON CONFLICT(id) DO UPDATE SET state=excluded.state,snapshot_json=excluded.snapshot_json,updated_at=CURRENT_TIMESTAMP",
            params![id, LOCAL_WORKSPACE, state, snapshot],
        )?;
        Ok(())
    }
    pub fn history(&self) -> Result<Vec<serde_json::Value>> {
        let c = self.connection()?;
        let mut statement = c.prepare("SELECT id,state,snapshot_json,updated_at FROM jobs WHERE workspace_id=?1 ORDER BY updated_at DESC, rowid DESC LIMIT 20")?;
        let rows = statement.query_map([LOCAL_WORKSPACE], |row| {
            let raw: String = row.get(2)?;
            let snapshot = serde_json::from_str::<serde_json::Value>(&raw).map_err(|error| rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(error)))?;
            Ok(serde_json::json!({"id":row.get::<_,String>(0)?,"state":row.get::<_,String>(1)?,"snapshot":snapshot,"updatedAt":row.get::<_,String>(3)?}))
        })?;
        rows.collect()
    }
    pub fn rdap_get(&self, key: &str) -> Result<Option<CacheEntry>> {
        let c = self.connection()?;
        let mut stmt = c.prepare(
            "SELECT response_safe, source, fetched_at, expires_at FROM whois_cache WHERE key=?1",
        )?;
        let mut rows = stmt.query([key])?;
        match rows.next()? {
            Some(row) => Ok(Some(CacheEntry {
                response: row.get(0)?,
                source: row.get(1)?,
                fetched_at: row.get(2)?,
                expires_at: row.get(3)?,
            })),
            None => Ok(None),
        }
    }

    pub fn rdap_put(&self, key: &str, entry: &CacheEntry) -> Result<()> {
        let mut c = self.connection()?;
        let tx = c.transaction()?;
        tx.execute("INSERT INTO whois_cache(key,response_safe,source,fetched_at,expires_at) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(key) DO UPDATE SET response_safe=excluded.response_safe,source=excluded.source,fetched_at=excluded.fetched_at,expires_at=excluded.expires_at", params![key,entry.response,entry.source,entry.fetched_at,entry.expires_at])?;
        tx.execute("DELETE FROM whois_cache WHERE key IN (SELECT key FROM whois_cache ORDER BY fetched_at DESC, key DESC LIMIT -1 OFFSET 256)", [])?;
        tx.commit()
    }

    pub fn settings(&self) -> Result<Settings> {
        let c = self.connection()?;
        let mut statement = c.prepare("SELECT value_json FROM settings WHERE key='appearance'")?;
        let mut rows = statement.query([])?;
        if let Some(row) = rows.next()? {
            let raw: String = row.get(0)?;
            serde_json::from_str(&raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        } else {
            Ok(Settings::default())
        }
    }
    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        let raw = serde_json::to_string(settings)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        self.connection()?.execute("INSERT INTO settings(key,value_json) VALUES ('appearance',?1) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json", [raw])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rdap_cache_upgrade_and_reopen() {
        let dir = std::env::temp_dir().join(format!("netstudio-cache-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(include_str!("../migrations/0001.sql"))
                .unwrap();
            c.pragma_update(None, "user_version", 1).unwrap();
        }
        let store = Store::initialize(&path).unwrap();
        assert!(store.rdap_get("8.8.8.8").unwrap().is_none());
        store
            .rdap_put(
                "8.8.8.8",
                &CacheEntry {
                    response: "{}".into(),
                    source: "fixture".into(),
                    fetched_at: 1,
                    expires_at: 2,
                },
            )
            .unwrap();
        let reopened = Store::initialize(&path).unwrap();
        assert_eq!(reopened.rdap_get("8.8.8.8").unwrap().unwrap().expires_at, 2);
        assert_eq!(reopened.settings().unwrap().locale, "ru");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn migration_and_recovery() {
        let dir = std::env::temp_dir().join(format!("netstudio-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        let store = Store::initialize(&path).unwrap();
        store.save_job("test", "running", "{}").unwrap();
        let reopened = Store::initialize(&path).unwrap();
        assert_eq!(reopened.history().unwrap()[0]["state"], "interrupted");
        reopened
            .save_settings(&Settings {
                locale: "en".into(),
                theme: "dark".into(),
            })
            .unwrap();
        assert_eq!(reopened.settings().unwrap().locale, "en");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
