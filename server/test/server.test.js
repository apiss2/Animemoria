import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { after, before, beforeEach, test } from "node:test";
import { fileURLToPath } from "node:url";

import { convertV4MiniflareOptions, Miniflare } from "miniflare";

const platformWith = (options) => new Miniflare(convertV4MiniflareOptions(options));

import { handle } from "../src/app.js";
import { sha256, toHex } from "../src/hash.js";
import { maintain } from "../src/store.js";

const NOW = Date.parse("2026-06-15T12:30:00Z");
const DAY = 24 * 60 * 60 * 1000;
const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const statements = read("../migrations/0001_init.sql")
  .split(";")
  .filter((statement) => statement.trim());

let platform;
let env;

const migrate = async (db) => {
  for (const statement of statements) await db.prepare(statement).run();
};

before(async () => {
  platform = platformWith({ modules: true, script: "export default {}", d1Databases: ["DB"] });
  env = {
    DB: await platform.getD1Database("DB"),
    IP_HASH_SALT: "salt",
    EVENTS_PER_ID_PER_HOUR: "200",
    EVENTS_PER_IP_PER_HOUR: "1000",
  };
  await migrate(env.DB);
});

after(() => platform.dispose());

beforeEach(async () => {
  for (const table of ["raw_events", "bucket_counts", "rate_limits"]) {
    await env.DB.prepare(`DELETE FROM ${table}`).run();
  }
});

const person = async () => {
  const pair = await crypto.subtle.generateKey("Ed25519", true, ["sign", "verify"]);
  const raw = await crypto.subtle.exportKey("raw", pair.publicKey);
  return { key: pair.privateKey, publicKey: toHex(raw), id: await sha256(raw) };
};

const signed = async (who, method, body, { at = NOW, address = "203.0.113.7", path = "/v1/events" } = {}) => {
  const timestamp = String(Math.floor(at / 1000));
  const message = `${method}\n${path}\n${timestamp}\n${await sha256(body)}`;
  const signature = await crypto.subtle.sign("Ed25519", who.key, new TextEncoder().encode(message));
  return new Request(`https://stats.invalid${path}`, {
    method,
    body: body || undefined,
    headers: {
      "CF-Connecting-IP": address,
      "X-Animemoria-PubKey": who.publicKey,
      "X-Animemoria-Timestamp": timestamp,
      "X-Animemoria-Signature": toHex(signature),
    },
  });
};

const event = (changes = {}) => ({
  work_title: "作品",
  episode: "第11話",
  position_bucket: 750,
  service_id: "danime",
  capture_type: "screenshot",
  confidence: 0.95,
  app_version: "0.1.0",
  timestamp_hour: "2026-06-15T12:00:00Z",
  ...changes,
});

const send = async (who, events, options, settings = env) =>
  (await handle(await signed(who, "POST", JSON.stringify({ events }), options), settings, NOW)).status;

const count = async (table = "raw_events") =>
  (await env.DB.prepare(`SELECT COUNT(*) AS rows FROM ${table}`).first()).rows;

const scenes = (length, from = 0) =>
  Array.from({ length }, (_, index) => event({ position_bucket: (from + index) * 5 }));

test("a signed batch is stored under the hash of the public key", async () => {
  const who = await person();
  assert.equal(await send(who, [event()]), 202);
  const row = await env.DB.prepare("SELECT * FROM raw_events").first();
  assert.equal(row.anonymous_id, who.id);
  assert.equal(row.event_date, "2026-06-15");
});

test("forged or stale requests are refused", async () => {
  const who = await person();
  const other = await person();
  const body = JSON.stringify({ events: [event()] });
  const status = async (request) => (await handle(request, env, NOW)).status;
  const tampered = await signed(who, "POST", body);
  const altered = new Request(tampered, { body: body.replace("750", "755") });
  assert.equal(await status(altered), 401);
  const impersonated = await signed(who, "POST", body);
  impersonated.headers.set("X-Animemoria-PubKey", other.publicKey);
  assert.equal(await status(impersonated), 401);
  const unsigned = await signed(who, "POST", body);
  unsigned.headers.delete("X-Animemoria-Signature");
  assert.equal(await status(unsigned), 401);
  for (const at of [NOW - 601_000, NOW + 601_000]) {
    assert.equal(await status(await signed(who, "POST", body, { at })), 401);
  }
  for (const at of [NOW - 600_000, NOW + 600_000]) {
    assert.equal(await status(await signed(who, "POST", body, { at })), 202);
  }
  assert.equal(await count(), 1);
});

test("anything outside the listed fields and ranges is refused", async () => {
  const who = await person();
  const { episode, ...missing } = event();
  const refused = [
    event({ image: "data" }),
    event({ url: "https://example.com" }),
    event({ path: "C:/a.png" }),
    event({ window_title: "title" }),
    missing,
    event({ work_title: "" }),
    event({ work_title: "a".repeat(121) }),
    event({ episode: "a".repeat(41) }),
    event({ position_bucket: 7205 }),
    event({ position_bucket: -5 }),
    event({ position_bucket: 751 }),
    event({ position_bucket: "750" }),
    event({ service_id: "other" }),
    event({ capture_type: "video" }),
    event({ confidence: 0.79 }),
    event({ confidence: 1.01 }),
    event({ app_version: "latest" }),
    event({ timestamp_hour: "2026-06-15T12:30:00Z" }),
    event({ timestamp_hour: "2026-02-30T12:00:00Z" }),
    event({ timestamp_hour: "2026-06-01T12:00:00Z" }),
    event({ timestamp_hour: "2026-06-15T14:00:00Z" }),
    null,
  ];
  for (const one of refused) {
    assert.equal(await send(who, [one]), 400, JSON.stringify(one));
  }
  assert.equal(await send(who, []), 400);
  assert.equal(await send(who, scenes(51)), 400);
  for (const body of ["nonsense", JSON.stringify({ events: [event()], extra: 1 })]) {
    assert.equal((await handle(await signed(who, "POST", body), env, NOW)).status, 400, body);
  }
  assert.equal(await count(), 0);
  assert.equal(await send(who, scenes(50)), 202);
  const limits = event({ confidence: 0.8, position_bucket: 7200, episode: "" });
  assert.equal(await send(who, [limits]), 202);
});

test("other paths, methods and huge bodies are refused", async () => {
  const who = await person();
  const status = async (request) => (await handle(request, env, NOW)).status;
  assert.equal(await status(new Request("https://stats.invalid/v1/other")), 404);
  assert.equal(await status(new Request("https://stats.invalid/v1/events")), 405);
  assert.equal(await status(await signed(who, "POST", "a".repeat(128 * 1024 + 1))), 413);
});

test("the same scene from the same person counts once a day", async () => {
  const who = await person();
  assert.equal(await send(who, [event(), event({ capture_type: "replay" })]), 202);
  assert.equal(await send(who, [event()]), 202);
  assert.equal(await count(), 1);
  assert.equal(await send(who, [event({ timestamp_hour: "2026-06-14T12:00:00Z" })]), 202);
  assert.equal(await count(), 2);
});

test("one person is limited per hour", async () => {
  const who = await person();
  for (let batch = 0; batch < 4; batch += 1) {
    assert.equal(await send(who, scenes(50, batch * 50), { address: `203.0.113.${batch}` }), 202);
  }
  assert.equal(await send(who, [event({ position_bucket: 5000 })], { address: "203.0.113.9" }), 429);
  assert.equal(await count(), 200);
});

test("one address is limited across keys and is never stored", async () => {
  const settings = { ...env, EVENTS_PER_IP_PER_HOUR: "3" };
  const address = "198.51.100.23";
  for (let index = 0; index < 3; index += 1) {
    assert.equal(await send(await person(), [event()], { address }, settings), 202);
  }
  assert.equal(await send(await person(), [event()], { address }, settings), 429);
  assert.equal(await send(await person(), [event()], { address: "198.51.100.24" }, settings), 202);
  for (const table of ["raw_events", "rate_limits", "bucket_counts"]) {
    const { results } = await env.DB.prepare(`SELECT * FROM ${table}`).all();
    assert.ok(!JSON.stringify(results).includes(address), table);
  }
});

test("a missing salt stops the server from counting addresses", async () => {
  const who = await person();
  await assert.rejects(send(who, [event()], {}, { ...env, IP_HASH_SALT: "" }));
  await assert.rejects(send(who, [event()], {}, { ...env, EVENTS_PER_ID_PER_HOUR: "none" }));
  assert.equal(await count(), 0);
});

test("only the owner can delete their events", async () => {
  const owner = await person();
  const other = await person();
  await send(owner, scenes(3));
  await send(other, scenes(2));
  const erase = async (request) => (await handle(request, env, NOW)).status;
  const forged = await signed(other, "DELETE", "");
  forged.headers.set("X-Animemoria-PubKey", owner.publicKey);
  assert.equal(await erase(forged), 401);
  assert.equal(await erase(await signed(owner, "DELETE", "", { at: NOW - 601_000 })), 401);
  assert.equal(await erase(await signed(owner, "DELETE", "x")), 400);
  assert.equal(await count(), 5);
  assert.equal(await erase(await signed(other, "DELETE", "")), 200);
  assert.equal(await count(), 3);
  assert.equal(await erase(await signed(owner, "DELETE", "")), 200);
  assert.equal(await count(), 0);
});

const store = (id, date, bucket = 0) =>
  env.DB.prepare(
    `INSERT INTO raw_events (anonymous_id, work_title, episode, position_bucket, service_id,
       capture_type, confidence, app_version, timestamp_hour, event_date)
     VALUES (?1, '作品', '第1話', ?2, 'danime', 'screenshot', 0.95, '0.1.0', ?3, ?4)`,
  )
    .bind(id, bucket, `${date}T00:00:00Z`, date)
    .run();

test("events older than ninety days are counted and then removed", async () => {
  const daysAgo = (days) => new Date(NOW - days * DAY).toISOString().slice(0, 10);
  await store("a", daysAgo(91));
  await store("b", daysAgo(91));
  await store("a", daysAgo(90));
  await env.DB.prepare("INSERT INTO rate_limits VALUES ('old', '2026-06-13T12', 1), ('new', '2026-06-15T12', 1)").run();
  await maintain(env.DB, NOW);
  await maintain(env.DB, NOW);
  assert.equal(await count(), 1);
  const { results } = await env.DB.prepare("SELECT event_date, users, captures FROM bucket_counts").all();
  assert.deepEqual(results, [{ event_date: daysAgo(91), users: 2, captures: 2 }]);
  assert.equal(await count("rate_limits"), 1);
});

const query = async (name) =>
  (await env.DB.prepare(read(`../queries/${name}.sql`).trim().replace(/;$/, "")).all()).results;

test("rankings show nothing that fewer than ten people share", async () => {
  for (let index = 0; index < 9; index += 1) {
    await store(`user${index}`, "2026-06-10", 30);
    await store(`user${index}`, "2026-06-11", 30);
  }
  assert.deepEqual(await query("top_works"), []);
  assert.deepEqual(await query("top_scenes"), []);
  await store("user9", "2026-06-10", 30);
  await store("user9", "2026-06-10", 60);
  assert.deepEqual(await query("top_works"), [{ work_title: "作品", users: 10, captures: 20 }]);
  assert.deepEqual(await query("top_scenes"), [
    { work_title: "作品", episode: "第1話", place: 1, position_bucket: 30, users: 10, captures: 19 },
  ]);
});

test("the deployed entry verifies signatures and runs its schedule", async () => {
  const source = fileURLToPath(new URL("../src", import.meta.url));
  const worker = platformWith({
    modulesRoot: source,
    modules: ["index", "app", "auth", "hash", "schema", "store"].map((name) => ({
      type: "ESModule",
      path: `${source}/${name}.js`,
    })),
    compatibilityDate: "2026-09-01",
    d1Databases: ["DB"],
    bindings: { IP_HASH_SALT: "salt", EVENTS_PER_ID_PER_HOUR: "200", EVENTS_PER_IP_PER_HOUR: "1000" },
  });
  try {
    await migrate(await worker.getD1Database("DB"));
    const who = await person();
    const now = Date.now();
    const hour = new Date(now - (now % 3_600_000)).toISOString().replace(".000Z", "Z");
    const request = await signed(who, "POST", JSON.stringify({ events: [event({ timestamp_hour: hour })] }), { at: now });
    const response = await worker.dispatchFetch(request.url, {
      method: "POST",
      headers: Object.fromEntries(request.headers),
      body: await request.text(),
    });
    assert.equal(response.status, 202);
    const { outcome } = await (await worker.getWorker()).scheduled({ scheduledTime: new Date(now + 200 * DAY) });
    assert.equal(outcome, "ok");
    const db = await worker.getD1Database("DB");
    assert.equal((await db.prepare("SELECT COUNT(*) AS rows FROM bucket_counts").first()).rows, 1);
  } finally {
    await worker.dispose();
  }
});
