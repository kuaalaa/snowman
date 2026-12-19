CREATE TABLE IF NOT EXISTS warp_config (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    enabled INTEGER NOT NULL DEFAULT 1,
    auto_rotate INTEGER NOT NULL DEFAULT 1,
    route_free_model INTEGER NOT NULL DEFAULT 1,
    proxy_port INTEGER NOT NULL DEFAULT 40000,
    max_rotations INTEGER NOT NULL DEFAULT 3,
    reset_registration INTEGER NOT NULL DEFAULT 1,
    verify_ip INTEGER NOT NULL DEFAULT 1,
    timeout_secs INTEGER NOT NULL DEFAULT 45
);

CREATE TABLE IF NOT EXISTS token_requests (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    chat_id TEXT,
    request_id TEXT,
    ts INTEGER NOT NULL,
    provider TEXT NOT NULL,
    model TEXT NOT NULL,
    status TEXT NOT NULL,
    error TEXT,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL DEFAULT 0,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    rotations INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS token_requests_ts ON token_requests(ts);
CREATE INDEX IF NOT EXISTS token_requests_model ON token_requests(model);

CREATE TABLE IF NOT EXISTS warp_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    ts INTEGER NOT NULL,
    kind TEXT NOT NULL,
    reason TEXT,
    old_ip TEXT,
    new_ip TEXT,
    success INTEGER NOT NULL DEFAULT 1,
    attempts INTEGER NOT NULL DEFAULT 1,
    duration_ms INTEGER NOT NULL DEFAULT 0,
    message TEXT
);
CREATE INDEX IF NOT EXISTS warp_events_ts ON warp_events(ts);

INSERT OR IGNORE INTO warp_config (id) VALUES (1);
