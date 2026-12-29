import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const HOST = "dev.animemoria.probe";
const REGISTRY = {
  chrome: `HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\${HOST}`,
  edge: `HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\${HOST}`,
};

const [browser, executable, hostBinary, workDirectory, scale] = process.argv.slice(2);
const mac = process.platform === "darwin";
if (!REGISTRY[browser] || !scale) {
  throw new Error(
    "usage: drive.mjs <chrome|edge> <browser exe> <host exe> <work dir> <scale factor | bookmarks | plain on macOS>",
  );
}
const work = resolve(workDirectory);
const profile = join(work, `${browser}-${scale}-profile`);
mkdirSync(join(profile, "Default"), { recursive: true });
if (mac) {
  writeFileSync(
    join(profile, "Default", "Preferences"),
    JSON.stringify({ bookmark_bar: { show_on_all_tabs: scale === "bookmarks" } }),
  );
}

const child = spawn(
  executable,
  [
    "--remote-debugging-pipe",
    "--enable-unsafe-extension-debugging",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-features=CalculateNativeWinOcclusion",
    "--disable-backgrounding-occluded-windows",
    "--disable-renderer-backgrounding",
    `--user-data-dir=${profile}`,
    ...(mac ? [] : [`--force-device-scale-factor=${scale}`]),
    "about:blank",
  ],
  { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
);
const [, , , input, output] = child.stdio;

const measurer = mac ? spawn(resolve(hostBinary), [], { stdio: ["pipe", "pipe", "inherit"] }) : null;
let received = Buffer.alloc(0);
const replies = [];
measurer?.stdout.on("data", (chunk) => {
  received = Buffer.concat([received, chunk]);
  while (received.length >= 4 && received.length >= 4 + received.readUInt32LE(0)) {
    const end = 4 + received.readUInt32LE(0);
    replies.shift()(received.subarray(4, end).toString("utf8"));
    received = received.subarray(end);
  }
});

function measureLocally(payload) {
  const body = Buffer.from(payload);
  const length = Buffer.alloc(4);
  length.writeUInt32LE(body.length);
  measurer.stdin.write(Buffer.concat([length, body]));
  return new Promise((done) => replies.push(done));
}

const RELAY = `
  chrome.runtime.sendNativeMessage = (host, message) =>
    new Promise((done) => {
      globalThis.answer = (reply) => done(JSON.parse(reply));
      globalThis.requestMeasurement(JSON.stringify(message));
    });
`;

const pending = new Map();
let buffered = "";
let lastId = 0;
output.setEncoding("utf8");
output.on("data", (chunk) => {
  const parts = (buffered + chunk).split("\0");
  buffered = parts.pop();
  for (const message of parts.map((part) => JSON.parse(part))) {
    if (message.method === "Runtime.bindingCalled") {
      measureLocally(message.params.payload).then((reply) =>
        send("Runtime.evaluate", { expression: `answer(${JSON.stringify(reply)})` }, message.sessionId),
      );
    }
    const waiting = pending.get(message.id);
    if (!waiting) continue;
    pending.delete(message.id);
    if (message.error) waiting.reject(new Error(message.error.message));
    else waiting.resolve(message.result);
  }
});

function send(method, params = {}, sessionId) {
  const id = ++lastId;
  input.write(`${JSON.stringify({ id, method, params, sessionId })}\0`);
  return new Promise((done, reject) => pending.set(id, { resolve: done, reject }));
}

const manifest = join(work, `${browser}-${HOST}.json`);
try {
  const { id } = await send("Extensions.loadUnpacked", {
    path: fileURLToPath(new URL("extension", import.meta.url)),
  });
  writeFileSync(
    manifest,
    JSON.stringify({
      name: HOST,
      description: "Animemoria probe",
      path: resolve(hostBinary),
      type: "stdio",
      allowed_origins: [`chrome-extension://${id}/`],
    }),
  );
  if (!mac) execFileSync("reg", ["add", REGISTRY[browser], "/ve", "/d", manifest, "/f"]);
  const { targetId } = await send("Target.createTarget", {
    url: `chrome-extension://${id}/probe.html`,
    newWindow: true,
  });
  const { sessionId } = await send("Target.attachToTarget", { targetId, flatten: true });
  if (mac) {
    await send("Runtime.enable", {}, sessionId);
    await send("Runtime.addBinding", { name: "requestMeasurement" }, sessionId);
    await send("Runtime.evaluate", { expression: RELAY }, sessionId);
  }
  let outcome = null;
  while (!outcome) {
    await new Promise((done) => setTimeout(done, 2000));
    const { result } = await send(
      "Runtime.evaluate",
      { expression: "JSON.stringify(globalThis.outcome ?? null)", returnByValue: true },
      sessionId,
    );
    outcome = JSON.parse(result.value ?? "null");
  }
  if (outcome.error) throw new Error(outcome.error);
  writeFileSync(join(work, `${browser}-${scale}.json`), JSON.stringify(outcome.results));
  console.log(`${outcome.results.length} patterns written`);
} finally {
  measurer?.stdin.end();
  try {
    if (!mac) execFileSync("reg", ["delete", REGISTRY[browser], "/f"]);
  } catch (error) {
    console.error(`registry cleanup failed: ${error.message}`);
  }
  await send("Browser.close").catch((error) => console.error(error.message));
}
