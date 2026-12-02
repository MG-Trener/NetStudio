-- Only an unexecuted proposal is persisted. It is never an authority to mutate.
CREATE TABLE network_preparation (
    slot INTEGER PRIMARY KEY CHECK(slot = 1),
    id TEXT NOT NULL UNIQUE,
    payload TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
