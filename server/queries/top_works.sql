SELECT
    work_title,
    COUNT(DISTINCT anonymous_id) AS users,
    COUNT(*) AS captures
FROM raw_events
GROUP BY work_title
HAVING COUNT(DISTINCT anonymous_id) >= 10
ORDER BY users DESC, captures DESC, work_title
LIMIT 20;
