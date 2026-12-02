CREATE TABLE whois_cache (
    key TEXT PRIMARY KEY,
    response_safe TEXT NOT NULL,
    source TEXT NOT NULL,
    fetched_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX whois_cache_fetched ON whois_cache(fetched_at DESC);
