import { authenticate } from "./auth.js";
import { sha256 } from "./hash.js";
import { parseEvents } from "./schema.js";
import { allow, hourOf, insert, remove } from "./store.js";

const answer = (status, body = {}) => Response.json(body, { status });

const setting = (env, name) => {
  const value = env[name];
  if (!value) throw new Error(`${name} is not set`);
  return value;
};

const limit = (env, name) => {
  const value = Number(setting(env, name));
  if (!Number.isInteger(value) || value < 1) throw new Error(`${name} is not a count`);
  return value;
};

const receive = async (request, env, anonymousId, body, now) => {
  const events = parseEvents(body, now);
  const address = request.headers.get("CF-Connecting-IP");
  if (!events || !address) return answer(400);
  const hour = hourOf(now);
  const origin = await sha256(`${address}\n${setting(env, "IP_HASH_SALT")}\n${hour.slice(0, 10)}`);
  const scopes = [
    [`ip:${origin}`, limit(env, "EVENTS_PER_IP_PER_HOUR")],
    [`id:${anonymousId}`, limit(env, "EVENTS_PER_ID_PER_HOUR")],
  ];
  for (const [scope, most] of scopes) {
    if (!(await allow(env.DB, scope, hour, events.length, most))) return answer(429);
  }
  await insert(env.DB, anonymousId, events);
  return answer(202, { accepted: events.length });
};

export const handle = async (request, env, now) => {
  const largest = 128 * 1024;
  if (new URL(request.url).pathname !== "/v1/events") return answer(404);
  if (request.method !== "POST" && request.method !== "DELETE") return answer(405);
  const body = await request.arrayBuffer();
  if (body.byteLength > largest) return answer(413);
  const anonymousId = await authenticate(request, body, now);
  if (!anonymousId) return answer(401);
  if (request.method === "POST") return receive(request, env, anonymousId, body, now);
  if (body.byteLength > 0) return answer(400);
  await remove(env.DB, anonymousId);
  return answer(200);
};
