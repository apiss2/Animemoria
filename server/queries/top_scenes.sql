WITH scenes AS (
    SELECT
        work_title,
        episode,
        position_bucket,
        COUNT(DISTINCT anonymous_id) AS users,
        COUNT(*) AS captures
    FROM raw_events
    GROUP BY work_title, episode, position_bucket
    HAVING COUNT(DISTINCT anonymous_id) >= 10
),
ranked AS (
    SELECT
        *,
        ROW_NUMBER() OVER (
            PARTITION BY work_title, episode
            ORDER BY users DESC, captures DESC, position_bucket
        ) AS place
    FROM scenes
)
SELECT work_title, episode, place, position_bucket, users, captures
FROM ranked
WHERE place <= 5
ORDER BY work_title, episode, place;
