const HOST = "dev.animemoria.probe";
const ZOOMS = [0.8, 1, 1.25, 1.5, 2];
const WINDOWS = [
  { state: "normal", left: 40, top: 20, width: 900, height: 700 },
  { state: "normal", left: 60, top: 10, width: 1280, height: 800 },
  { state: "normal", left: 0, top: 0, width: 1600, height: 1000 },
  { state: "maximized" },
  { state: "fullscreen" },
];

const video = document.querySelector("video");
const canvas = document.createElement("canvas");
canvas.width = 640;
canvas.height = 480;
const context = canvas.getContext("2d");
setInterval(() => {
  context.fillStyle = "#ff00ff";
  context.fillRect(0, 0, canvas.width, canvas.height);
}, 100);
video.srcObject = canvas.captureStream();

const settle = () => new Promise((resolve) => setTimeout(resolve, 1800));

function onScreen(target) {
  if (target.state !== "normal") return target;
  return {
    ...target,
    width: Math.min(target.width, Math.floor(screen.width * 1.3)),
    height: Math.min(target.height, Math.floor(screen.height * 1.3)),
  };
}

const painted = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));

async function zoomed(tabId, zoom, baseRatio) {
  await chrome.tabs.setZoom(tabId, zoom);
  for (let attempt = 0; attempt < 50; attempt += 1) {
    if (Math.abs(devicePixelRatio - baseRatio * zoom) < 0.01) return;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  throw new Error(`zoom ${zoom} was not applied`);
}

function metrics() {
  const box = video.getBoundingClientRect();
  return {
    left: box.left,
    top: box.top,
    width: box.width,
    height: box.height,
    videoWidth: video.videoWidth,
    videoHeight: video.videoHeight,
    innerWidth,
    innerHeight,
    dpr: devicePixelRatio,
  };
}

async function measure(windowId, tabId, baseRatio, target, zoom) {
  await chrome.windows.update(windowId, { state: "normal" });
  await chrome.windows.update(windowId, onScreen(target));
  await chrome.windows.update(windowId, { focused: true });
  await zoomed(tabId, zoom, baseRatio);
  await settle();
  await painted();
  for (let attempt = 0; attempt < 5; attempt += 1) {
    const sent = metrics();
    const reply = await chrome.runtime.sendNativeMessage(HOST, sent);
    if (JSON.stringify(sent) === JSON.stringify(metrics())) {
      return { state: target.state, size: target.width ?? null, zoom, dpr: sent.dpr, retries: attempt, ...reply };
    }
    await settle();
  }
  throw new Error("metrics kept changing during capture");
}

async function run() {
  const tab = await chrome.tabs.getCurrent();
  await chrome.tabs.setZoom(tab.id, 1);
  await settle();
  const baseRatio = devicePixelRatio;
  const results = [];
  for (const target of WINDOWS) {
    for (const zoom of ZOOMS) {
      results.push(await measure(tab.windowId, tab.id, baseRatio, target, zoom));
    }
  }
  await chrome.tabs.setZoom(tab.id, 1);
  return results;
}

run().then(
  (results) => { globalThis.outcome = { results }; },
  (error) => { globalThis.outcome = { error: String(error) }; },
);
