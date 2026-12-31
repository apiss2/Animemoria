const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;

const text = (value, least, most) =>
  typeof value === "string" && [...value].length >= least && [...value].length <= most;

const recentHour = (value, now) => {
  if (typeof value !== "string" || !/^\d{4}-\d{2}-\d{2}T\d{2}:00:00Z$/.test(value)) return false;
  const at = Date.parse(value);
  if (Number.isNaN(at) || new Date(at).toISOString() !== value.replace("Z", ".000Z")) return false;
  return at >= now - 8 * DAY && at <= now + HOUR;
};

const fields = {
  work_title: (value) => text(value, 1, 120),
  episode: (value) => text(value, 0, 40),
  position_bucket: (value) => Number.isInteger(value) && value >= 0 && value <= 7200 && value % 5 === 0,
  service_id: (value) => value === "danime",
  capture_type: (value) => ["screenshot", "replay", "recording", "gif", "pan"].includes(value),
  confidence: (value) => typeof value === "number" && value >= 0.8 && value <= 1,
  app_version: (value) => text(value, 5, 32) && /^\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(value),
  timestamp_hour: recentHour,
};

const holdsOnly = (value, names) =>
  typeof value === "object" &&
  value !== null &&
  !Array.isArray(value) &&
  Object.keys(value).length === names.length &&
  names.every((name) => Object.hasOwn(value, name));

const event = (value, now) =>
  holdsOnly(value, Object.keys(fields)) &&
  Object.entries(fields).every(([name, accepts]) => accepts(value[name], now));

export const parseEvents = (body, now) => {
  let parsed;
  try {
    parsed = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(body));
  } catch {
    return undefined;
  }
  if (!holdsOnly(parsed, ["events"])) return undefined;
  const { events } = parsed;
  const accepted =
    Array.isArray(events) && events.length >= 1 && events.length <= 50 && events.every((one) => event(one, now));
  return accepted ? events : undefined;
};
