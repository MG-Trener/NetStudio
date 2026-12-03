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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TerminalSettings {
    pub scheme: String,
    pub font: String,
    pub font_size: u8,
    pub cursor: String,
    pub cursor_blink: bool,
    pub scrollback: u32,
    pub scroll_on_input: bool,
    pub show_keys: bool,
    pub right_click: String,
}
impl Default for TerminalSettings {
    fn default() -> Self {
        Self {
            scheme: "dark".into(),
            font: "consolas".into(),
            font_size: 13,
            cursor: "block".into(),
            cursor_blink: true,
            scrollback: 3000,
            scroll_on_input: true,
            show_keys: true,
            right_click: "native".into(),
        }
    }
}
impl TerminalSettings {
    pub fn valid(&self) -> bool {
        matches!(self.scheme.as_str(), "dark" | "light" | "classic" | "amber")
            && matches!(self.font.as_str(), "consolas" | "cascadia" | "courier")
            && (10..=24).contains(&self.font_size)
            && matches!(self.cursor.as_str(), "block" | "bar" | "underline")
            && (500..=10000).contains(&self.scrollback)
            && matches!(self.right_click.as_str(), "native" | "copy")
    }
}

#[derive(Debug)]
pub struct CacheEntry {
    pub response: String,
    pub source: String,
    pub fetched_at: i64,
    pub expires_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SshProfile {
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub fingerprint: String,
    pub remember_password: bool,
    pub auth_method: String,
}

fn profile_row(row: &rusqlite::Row<'_>) -> Result<SshProfile> {
    Ok(SshProfile {
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        username: row.get(4)?,
        fingerprint: row.get(5)?,
        remember_password: row.get(6)?,
        auth_method: row.get(7)?,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FtpProfile {
    pub local_directory: String,
    pub remote_directory: String,
    pub security_mode: String,
    pub id: String,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub remember_password: bool,
}

fn ftp_profile_row(row: &rusqlite::Row<'_>) -> Result<FtpProfile> {
    Ok(FtpProfile {
        security_mode: row.get(6)?,
        local_directory: row.get(7)?,
        remote_directory: row.get(8)?,
        id: row.get(0)?,
        name: row.get(1)?,
        host: row.get(2)?,
        port: row.get(3)?,
        username: row.get(4)?,
        remember_password: row.get(5)?,
    })
}

#[derive(Clone)]
pub struct Store {
    path: PathBuf,
}
// Internal TCP recovery records, not a user-facing history.
const MIGRATIONS: [&str; 8] = [
    include_str!("../migrations/0001.sql"),
    include_str!("../migrations/0002.sql"),
    include_str!("../migrations/0003.sql"),
    include_str!("../migrations/0004.sql"),
    include_str!("../migrations/0005.sql"),
    include_str!("../migrations/0006.sql"),
    include_str!("../migrations/0007.sql"),
    include_str!("../migrations/0008.sql"),
];
const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

const MAX_COMPLETED_SCAN_RECORDS: usize = 20;
const MAX_SCAN_SNAPSHOT_BYTES: usize = 16 * 1024 * 1024;

fn prune_scan_records(connection: &Connection) -> Result<()> {
    connection.execute(
        "DELETE FROM jobs WHERE workspace_id=?1 AND type='tcp_scan'
         AND state IN ('completed','cancelled','failed','interrupted')
         AND id NOT IN (
           SELECT id FROM jobs WHERE workspace_id=?1 AND type='tcp_scan'
           AND state IN ('completed','cancelled','failed','interrupted')
           ORDER BY updated_at DESC,rowid DESC LIMIT ?2
         )",
        params![LOCAL_WORKSPACE, MAX_COMPLETED_SCAN_RECORDS as i64],
    )?;
    Ok(())
}

impl Store {
    pub fn initialize(path: &Path) -> Result<Self> {
        let store = Self { path: path.into() };
        let mut connection = store.connection()?;
        // Refuse newer databases before changing journal mode or applying migrations.
        let version: i64 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        connection.pragma_update(None, "journal_mode", "WAL")?;
        // Reserve the writer lock before reading the version again, so concurrent
        // initializers cannot both attempt the same ALTER TABLE.
        let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(rusqlite::Error::InvalidQuery);
        }
        for (index, sql) in MIGRATIONS.iter().enumerate().skip(version as usize) {
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (index + 1) as i64)?;
        }
        // Jobs do not restart after a crash. Preserve the persisted input snapshot.
        tx.execute("UPDATE jobs SET state='interrupted', updated_at=CURRENT_TIMESTAMP WHERE state IN ('running','cancelling')", [])?;
        prune_scan_records(&tx)?;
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
        if snapshot.len() > MAX_SCAN_SNAPSHOT_BYTES {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let mut connection = self.connection()?;
        let tx = connection.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO jobs(id,workspace_id,type,state,snapshot_json) VALUES (?1,?2,'tcp_scan',?3,?4)
             ON CONFLICT(id) DO UPDATE SET state=excluded.state,snapshot_json=excluded.snapshot_json,updated_at=CURRENT_TIMESTAMP",
            params![id, LOCAL_WORKSPACE, state, snapshot],
        )?;
        prune_scan_records(&tx)?;
        tx.commit()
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

    /// Single current unexecuted network proposal, not a privileged recovery journal.
    pub fn network_preparation_put(&self, id: &str, payload: &str, created_at: i64) -> Result<()> {
        if payload.len() > 2 * 1024 * 1024 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        self.connection()?.execute("INSERT INTO network_preparation(slot,id,payload,created_at) VALUES(1,?1,?2,?3) ON CONFLICT(slot) DO UPDATE SET id=excluded.id,payload=excluded.payload,created_at=excluded.created_at",params![id,payload,created_at])?;
        Ok(())
    }
    pub fn network_preparation_get(&self) -> Result<Option<String>> {
        use rusqlite::OptionalExtension;
        self.connection()?
            .query_row(
                "SELECT payload FROM network_preparation WHERE slot=1",
                [],
                |r| r.get(0),
            )
            .optional()
    }
    pub fn network_preparation_discard(&self, id: &str) -> Result<bool> {
        Ok(self.connection()?.execute(
            "DELETE FROM network_preparation WHERE slot=1 AND id=?1",
            [id],
        )? == 1)
    }

    pub fn ssh_profiles(&self) -> Result<Vec<SshProfile>> {
        let c = self.connection()?;
        let mut stmt = c.prepare("SELECT id,name,host,port,username,fingerprint,remember_password,auth_method FROM ssh_profiles ORDER BY name COLLATE NOCASE,id LIMIT 256")?;
        let rows = stmt.query_map([], profile_row)?;
        rows.collect()
    }

    pub fn ssh_profile(&self, id: &str) -> Result<Option<SshProfile>> {
        use rusqlite::OptionalExtension;
        self.connection()?.query_row("SELECT id,name,host,port,username,fingerprint,remember_password,auth_method FROM ssh_profiles WHERE id=?1", [id], profile_row).optional()
    }

    pub fn ssh_profile_insert(&self, profile: &SshProfile) -> Result<()> {
        let mut c = self.connection()?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let count: i64 = tx.query_row("SELECT count(*) FROM ssh_profiles", [], |row| row.get(0))?;
        if count >= 256 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        tx.execute("INSERT INTO ssh_profiles(id,name,host,port,username,fingerprint,remember_password,auth_method) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)", params![profile.id,profile.name,profile.host,profile.port,profile.username,profile.fingerprint,profile.remember_password,profile.auth_method])?;
        tx.commit()
    }

    pub fn ssh_profile_update(
        &self,
        id: &str,
        name: &str,
        remember: bool,
        auth_method: &str,
    ) -> Result<()> {
        if !matches!(auth_method, "password" | "key") || (remember && auth_method == "key") {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let n = self.connection()?.execute(
            "UPDATE ssh_profiles SET name=?2,remember_password=?3,auth_method=?4 WHERE id=?1",
            params![id, name, remember, auth_method],
        )?;
        if n == 1 {
            Ok(())
        } else {
            Err(rusqlite::Error::QueryReturnedNoRows)
        }
    }

    pub fn ssh_profile_delete(&self, id: &str) -> Result<()> {
        self.connection()?
            .execute("DELETE FROM ssh_profiles WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn ftp_profiles(&self) -> Result<Vec<FtpProfile>> {
        let c = self.connection()?;
        let mut stmt = c.prepare("SELECT id,name,host,port,username,remember_password,security_mode,local_directory,remote_directory FROM ftp_profiles ORDER BY name COLLATE NOCASE,id LIMIT 256")?;
        let rows = stmt.query_map([], ftp_profile_row)?;
        rows.collect()
    }

    pub fn ftp_profile(&self, id: &str) -> Result<Option<FtpProfile>> {
        use rusqlite::OptionalExtension;
        self.connection()?.query_row("SELECT id,name,host,port,username,remember_password,security_mode,local_directory,remote_directory FROM ftp_profiles WHERE id=?1", [id], ftp_profile_row).optional()
    }

    pub fn ftp_profile_insert(&self, p: &FtpProfile) -> Result<()> {
        let mut c = self.connection()?;
        let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let count: i64 = tx.query_row("SELECT count(*) FROM ftp_profiles", [], |r| r.get(0))?;
        if count >= 256 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        tx.execute("INSERT INTO ftp_profiles(id,name,host,port,username,remember_password,security_mode,local_directory,remote_directory) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)", params![p.id,p.name,p.host,p.port,p.username,p.remember_password,p.security_mode,p.local_directory,p.remote_directory])?;
        tx.commit()
    }

    pub fn ftp_profile_update(
        &self,
        id: &str,
        name: &str,
        remember: bool,
        local: &str,
        remote: &str,
    ) -> Result<()> {
        let n = self.connection()?.execute("UPDATE ftp_profiles SET name=?2,remember_password=?3,local_directory=?4,remote_directory=?5 WHERE id=?1",params![id,name,remember,local,remote])?;
        if n == 1 {
            Ok(())
        } else {
            Err(rusqlite::Error::QueryReturnedNoRows)
        }
    }

    pub fn ftp_profile_delete(&self, id: &str) -> Result<()> {
        let n = self
            .connection()?
            .execute("DELETE FROM ftp_profiles WHERE id=?1", [id])?;
        if n == 1 {
            Ok(())
        } else {
            Err(rusqlite::Error::QueryReturnedNoRows)
        }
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
    pub fn terminal_settings(&self) -> Result<TerminalSettings> {
        let c = self.connection()?;
        let mut statement = c.prepare("SELECT value_json FROM settings WHERE key='terminal.v1'")?;
        let mut rows = statement.query([])?;
        if let Some(row) = rows.next()? {
            let raw: String = row.get(0)?;
            if raw.len() > 4096 {
                return Err(rusqlite::Error::InvalidQuery);
            }
            let settings: TerminalSettings = serde_json::from_str(&raw).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })?;
            if !settings.valid() {
                return Err(rusqlite::Error::InvalidQuery);
            }
            Ok(settings)
        } else {
            Ok(TerminalSettings::default())
        }
    }
    pub fn save_terminal_settings(&self, settings: &TerminalSettings) -> Result<()> {
        if !settings.valid() {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let raw = serde_json::to_string(settings)
            .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        self.connection()?.execute("INSERT INTO settings(key,value_json) VALUES ('terminal.v1',?1) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json", [raw])?;
        Ok(())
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
    fn ftp_profiles_persist_across_reopen() {
        let dir = std::env::temp_dir().join(format!("netstudio-ftp-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        let store = Store::initialize(&path).unwrap();
        let p = FtpProfile {
            local_directory: String::new(),
            remote_directory: String::new(),
            security_mode: "explicit".into(),
            id: "fixture".into(),
            name: "Lab FTP".into(),
            host: "192.0.2.10".into(),
            port: 21,
            username: "test".into(),
            remember_password: false,
        };
        store.ftp_profile_insert(&p).unwrap();
        store
            .ftp_profile_update(&p.id, "Renamed", true, "C:\\Lab", "/incoming")
            .unwrap();
        drop(store);
        let store = Store::initialize(&path).unwrap();
        let saved = store.ftp_profile(&p.id).unwrap().unwrap();
        assert_eq!(saved.name, "Renamed");
        assert!(saved.remember_password);
        assert_eq!(saved.host, p.host);
        assert_eq!(saved.security_mode, "explicit");
        assert_eq!(saved.local_directory, "C:\\Lab");
        assert_eq!(saved.remote_directory, "/incoming");
        assert_eq!(store.ftp_profiles().unwrap().len(), 1);
        store.ftp_profile_delete(&p.id).unwrap();
        assert!(store.ftp_profiles().unwrap().is_empty());
        drop(store);
        std::fs::remove_dir_all(dir).unwrap();
    }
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
    fn ssh_profile_metadata_upgrade_and_crud() {
        let dir = std::env::temp_dir().join(format!("netstudio-profiles-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(include_str!("../migrations/0001.sql"))
                .unwrap();
            c.execute_batch(include_str!("../migrations/0002.sql"))
                .unwrap();
            c.pragma_update(None, "user_version", 2).unwrap();
        }
        let store = Store::initialize(&path).unwrap();
        let p = SshProfile {
            id: "fixture".into(),
            name: "Lab".into(),
            host: "192.0.2.1".into(),
            port: 22,
            username: "tester".into(),
            fingerprint: "fixture-pin".into(),
            remember_password: false,
            auth_method: "key".into(),
        };
        store.ssh_profile_insert(&p).unwrap();
        assert_eq!(
            store.ssh_profile(&p.id).unwrap().unwrap().auth_method,
            "key"
        );
        store
            .ssh_profile_update(&p.id, "Lab renamed", true, "password")
            .unwrap();
        let saved = Store::initialize(&path)
            .unwrap()
            .ssh_profile(&p.id)
            .unwrap()
            .unwrap();
        assert_eq!(saved.name, "Lab renamed");
        assert!(saved.remember_password);
        assert_eq!(saved.auth_method, "password");
        assert_eq!(saved.host, p.host);
        assert!(store.ssh_profile_update(&p.id, "Lab", true, "key").is_err());
        store
            .ssh_profile_update(&p.id, "Lab", false, "key")
            .unwrap();
        let key = store.ssh_profile(&p.id).unwrap().unwrap();
        assert_eq!(key.auth_method, "key");
        assert!(!key.remember_password);
        assert_eq!(store.ssh_profiles().unwrap().len(), 1);
        store.ssh_profile_delete(&p.id).unwrap();
        assert!(store.ssh_profiles().unwrap().is_empty());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn network_preparation_upgrade_reopen_and_compare_delete() {
        let dir = std::env::temp_dir().join(format!("netstudio-network-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(include_str!("../migrations/0001.sql"))
                .unwrap();
            c.execute_batch(include_str!("../migrations/0002.sql"))
                .unwrap();
            c.execute_batch(include_str!("../migrations/0003.sql"))
                .unwrap();
            c.pragma_update(None, "user_version", 3).unwrap();
        }
        let store = Store::initialize(&path).unwrap();
        assert!(store.network_preparation_get().unwrap().is_none());
        store.network_preparation_put("old", "{}", 1).unwrap();
        store
            .network_preparation_put("new", "{\"prepared\":true}", 2)
            .unwrap();
        let reopened = Store::initialize(&path).unwrap();
        assert!(!reopened.network_preparation_discard("old").unwrap());
        assert_eq!(
            reopened.network_preparation_get().unwrap().unwrap(),
            "{\"prepared\":true}"
        );
        assert!(reopened.network_preparation_discard("new").unwrap());
        assert!(reopened.network_preparation_get().unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn terminal_preferences_round_trip_and_reject_invalid_values() {
        let dir = std::env::temp_dir().join(format!("netstudio-terminal-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.db");
        let store = Store::initialize(&path).unwrap();
        assert_eq!(
            store.terminal_settings().unwrap(),
            TerminalSettings::default()
        );
        let mut settings = TerminalSettings {
            font_size: 18,
            scheme: "amber".into(),
            right_click: "copy".into(),
            ..TerminalSettings::default()
        };
        store.save_terminal_settings(&settings).unwrap();
        assert_eq!(
            Store::initialize(&path)
                .unwrap()
                .terminal_settings()
                .unwrap(),
            settings
        );
        settings.scrollback = 10001;
        assert!(store.save_terminal_settings(&settings).is_err());
        assert_eq!(store.settings().unwrap().locale, "ru");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn scan_retention_preserves_active_records_and_caps_terminal_records() {
        let dir =
            std::env::temp_dir().join(format!("netstudio-retention-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let store = Store::initialize(&dir.join("test.db")).unwrap();
        store.save_job("active", "running", "{}").unwrap();
        for i in 0..25 {
            store
                .save_job(&format!("done-{i}"), "completed", "{}")
                .unwrap();
        }
        let connection = store.connection().unwrap();
        let count: i64 = connection
            .query_row(
                "SELECT count(*) FROM jobs WHERE state='completed'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, MAX_COMPLETED_SCAN_RECORDS as i64);
        let active: i64 = connection
            .query_row("SELECT count(*) FROM jobs WHERE id='active'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(active, 1);
        assert!(store
            .save_job(
                "too-big",
                "completed",
                &"x".repeat(MAX_SCAN_SNAPSHOT_BYTES + 1)
            )
            .is_err());
        drop(connection);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_schema_version_upgrades_without_losing_existing_metadata() {
        for version in 0..=SCHEMA_VERSION {
            let dir =
                std::env::temp_dir().join(format!("netstudio-schema-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir(&dir).unwrap();
            let path = dir.join("test.db");
            {
                let c = Connection::open(&path).unwrap();
                for sql in MIGRATIONS.iter().take(version as usize) {
                    c.execute_batch(sql).unwrap();
                }
                c.pragma_update(None, "user_version", version).unwrap();
                if version >= 1 {
                    c.execute(
                        "INSERT INTO settings(key,value_json) VALUES('appearance',?1)",
                        [r#"{"locale":"en","theme":"dark"}"#],
                    )
                    .unwrap();
                }
                if version >= 3 {
                    c.execute("INSERT INTO ssh_profiles(id,name,host,port,username,fingerprint,remember_password) VALUES('ssh','Lab SSH','192.0.2.1',22,'tester','fixture',1)", []).unwrap();
                }
                if version >= 6 {
                    c.execute("INSERT INTO ftp_profiles(id,name,host,port,username,remember_password) VALUES('ftp','Lab FTP','192.0.2.2',21,'tester',1)", []).unwrap();
                }
            }
            let store = Store::initialize(&path).unwrap();
            let reopened = Store::initialize(&path).unwrap();
            {
                let c = reopened.connection().unwrap();
                let actual: i64 = c
                    .pragma_query_value(None, "user_version", |r| r.get(0))
                    .unwrap();
                assert_eq!(actual, SCHEMA_VERSION);
                let integrity: String = c
                    .query_row("PRAGMA integrity_check", [], |r| r.get(0))
                    .unwrap();
                assert_eq!(integrity, "ok");
            }
            assert_eq!(
                store.settings().unwrap().locale,
                if version >= 1 { "en" } else { "ru" }
            );
            if version >= 3 {
                let p = reopened.ssh_profile("ssh").unwrap().unwrap();
                assert_eq!(p.auth_method, "password");
                assert_eq!(p.host, "192.0.2.1");
                assert!(p.remember_password);
            }
            if version >= 6 {
                let p = reopened.ftp_profile("ftp").unwrap().unwrap();
                assert_eq!(p.security_mode, "plain");
                assert!(p.local_directory.is_empty() && p.remote_directory.is_empty());
                assert!(p.remember_password);
            }
            drop(store);
            drop(reopened);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }

    #[test]
    fn future_schema_is_rejected_and_failed_migration_rolls_back() {
        let dir =
            std::env::temp_dir().join(format!("netstudio-schema-fail-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let future = dir.join("future.db");
        {
            let c = Connection::open(&future).unwrap();
            c.execute_batch(
                "CREATE TABLE sentinel(value TEXT); INSERT INTO sentinel VALUES('keep');",
            )
            .unwrap();
            c.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
                .unwrap();
        }
        assert!(Store::initialize(&future).is_err());
        {
            let c = Connection::open(&future).unwrap();
            let version: i64 = c
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            let sentinel: String = c
                .query_row("SELECT value FROM sentinel", [], |r| r.get(0))
                .unwrap();
            assert_eq!(version, SCHEMA_VERSION + 1);
            assert_eq!(sentinel, "keep");
        }

        let broken = dir.join("broken.db");
        {
            let c = Connection::open(&broken).unwrap();
            for sql in MIGRATIONS.iter().take(7) {
                c.execute_batch(sql).unwrap();
            }
            c.pragma_update(None, "user_version", 7).unwrap();
            // The first statement in migration 8 succeeds; the second must fail.
            c.execute_batch(
                "ALTER TABLE ftp_profiles ADD COLUMN remote_directory TEXT NOT NULL DEFAULT '';",
            )
            .unwrap();
        }
        assert!(Store::initialize(&broken).is_err());
        {
            let c = Connection::open(&broken).unwrap();
            let version: i64 = c
                .pragma_query_value(None, "user_version", |r| r.get(0))
                .unwrap();
            let local_column: i64 = c.query_row(
                "SELECT count(*) FROM pragma_table_info('ftp_profiles') WHERE name='local_directory'",
                [], |r| r.get(0),
            ).unwrap();
            assert_eq!(version, 7);
            assert_eq!(local_column, 0);
        }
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
