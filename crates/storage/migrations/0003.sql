CREATE TABLE ssh_profiles (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    host TEXT NOT NULL,
    port INTEGER NOT NULL CHECK(port BETWEEN 1 AND 65535),
    username TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    remember_password INTEGER NOT NULL DEFAULT 0 CHECK(remember_password IN (0,1))
);
