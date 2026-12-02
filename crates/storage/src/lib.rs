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
        } else if version != 1 {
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
