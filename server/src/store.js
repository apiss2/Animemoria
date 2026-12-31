const DAY = 24 * 60 * 60 * 1000;

const date = (time) => new Date(time).toISOString().slice(0, 10);

export const hourOf = (time) => new Date(time).toISOString().slice(0, 13);

export const allow = async (db, scope, hour, amount, limit) => {
  if (amount > limit) return false;
  const row = await db
    .prepare(
      `INSERT INTO rate_limits (scope, hour, count) VALUES (?1, ?2, ?3)
       ON CONFLICT (scope, hour) DO UPDATE SET count = count + excluded.count
       WHERE count + excluded.count <= ?4
       RETURNING count`,
    )
    .bind(scope, hour, amount, limit)
    .first();
  return row !== null;
};

export const insert = (db, anonymousId, events) => {
  const statement = db.prepare(
    `INSERT OR IGNORE INTO raw_events (anonymous_id, work_title, episode, position_bucket,
       service_id, capture_type, confidence, app_version, timestamp_hour, event_date)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)`,
  );
  return db.batch(
    events.map((event) =>
      statement.bind(
        anonymousId,
        event.work_title,
        event.episode,
        event.position_bucket,
        event.service_id,
        event.capture_type,
        event.confidence,
        event.app_version,
        event.timestamp_hour,
        event.timestamp_hour.slice(0, 10),
      ),
    ),
  );
};

export const remove = (db, anonymousId) =>
  db.prepare("DELETE FROM raw_events WHERE anonymous_id = ?1").bind(anonymousId).run();

export const maintain = (db, now) => {
  const cutoff = date(now - 90 * DAY);
  return db.batch([
    db
      .prepare(
        `INSERT INTO bucket_counts (work_title, episode, position_bucket, event_date, users, captures)
         SELECT work_title, episode, position_bucket, event_date, COUNT(DISTINCT anonymous_id), COUNT(*)
         FROM raw_events WHERE event_date < ?1
         GROUP BY work_title, episode, position_bucket, event_date
         ON CONFLICT (work_title, episode, position_bucket, event_date)
         DO UPDATE SET users = users + excluded.users, captures = captures + excluded.captures`,
      )
      .bind(cutoff),
    db.prepare("DELETE FROM raw_events WHERE event_date < ?1").bind(cutoff),
    db.prepare("DELETE FROM rate_limits WHERE hour < ?1").bind(hourOf(now - DAY)),
  ]);
};
