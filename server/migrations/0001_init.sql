CREATE TABLE raw_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    anonymous_id TEXT NOT NULL,
    work_title TEXT NOT NULL,
    episode TEXT NOT NULL,
    position_bucket INTEGER NOT NULL,
    service_id TEXT NOT NULL,
    capture_type TEXT NOT NULL,
    confidence REAL NOT NULL,
    app_version TEXT NOT NULL,
    timestamp_hour TEXT NOT NULL,
    event_date TEXT NOT NULL,
    UNIQUE (anonymous_id, work_title, episode, position_bucket, event_date)
);

CREATE INDEX raw_events_by_date ON raw_events (event_date);

CREATE INDEX raw_events_by_scene ON raw_events (work_title, episode, position_bucket);

CREATE TABLE bucket_counts (
    work_title TEXT NOT NULL,
    episode TEXT NOT NULL,
    position_bucket INTEGER NOT NULL,
    event_date TEXT NOT NULL,
    users INTEGER NOT NULL,
    captures INTEGER NOT NULL,
    PRIMARY KEY (work_title, episode, position_bucket, event_date)
);

CREATE TABLE rate_limits (
    scope TEXT NOT NULL,
    hour TEXT NOT NULL,
    count INTEGER NOT NULL,
    PRIMARY KEY (scope, hour)
);
