"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const { parseHTML } = require("linkedom");

require("../adapters/common.js");
require("../adapters/danime.js");
require("../adapters/dmmtv.js");
require("../report.js");

const animemoria = globalThis.animemoria;

const page = (name, values = {}) => {
  let html = readFileSync(join(__dirname, "fixtures", `${name}.html`), "utf8");
  for (const [key, value] of Object.entries(values)) html = html.replace(`__${key}__`, value);
  return parseHTML(html).document;
};

const view = (document, hostname, video = {}) => {
  const element = document.querySelector("video");
  if (element) {
    Object.assign(element, { paused: false, ended: false, currentTime: 61.5, videoWidth: 1920, videoHeight: 1080 }, video);
    element.getBoundingClientRect = () => ({ left: 10, top: 20, width: 640, height: 360 });
  }
  return {
    document,
    location: { hostname, href: `https://${hostname}/watch` },
    innerWidth: 800,
    innerHeight: 600,
    devicePixelRatio: 1.5,
  };
};

const danime = "animestore.docomo.ne.jp";
const dmm = "tv.dmm.com";

const works = [
  ["葬送のフリーレン", "第1話"],
  ["【推しの子】", "#02"],
  ["Re:ゼロから始める異世界生活 2nd season", "第26話"],
  ["SPY×FAMILY", "MISSION:3"],
  ["かぐや様は告らせたい？", "第12話"],
  ["ようこそ実力至上主義の教室へ", "特別編"],
  ["ぼっち・ざ・ろっく！", "#08"],
  ["進撃の巨人 The Final Season", "第75話"],
];

test("dアニメストア reads the work, episode and playback", () => {
  for (const [title, episode] of works) {
    const document = page("danime", { TITLE: title, EPISODE: episode, SUBTITLE: "旅立ち" });
    const report = animemoria.report(view(document, danime));
    assert.equal(report.workTitle, title);
    assert.equal(report.episode, episode);
    assert.equal(report.service, "danime");
    assert.equal(report.position, 61.5);
    assert.equal(report.playing, true);
    assert.equal(report.confidence, 0.95);
    assert.deepEqual(report.video, {
      left: 10, top: 20, width: 640, height: 360,
      innerWidth: 800, innerHeight: 600, devicePixelRatio: 1.5,
      videoWidth: 1920, videoHeight: 1080,
    });
  }
});

test("DMM TV reads structured data", () => {
  const data = { "@type": "TVEpisode", episodeNumber: 4, partOfSeries: { name: "ダンジョン飯" } };
  const document = page("dmmtv-structured", { DATA: JSON.stringify(data) });
  const report = animemoria.report(view(document, dmm));
  assert.deepEqual([report.workTitle, report.episode], ["ダンジョン飯", "4"]);
});

test("DMM TV reads the page title", () => {
  const cases = [
    ["葬送のフリーレン 第1話 冒険の終わり | DMM TV", "葬送のフリーレン", "第1話"],
    ["ダンジョン飯 #12 - DMM TV", "ダンジョン飯", "#12"],
    ["薬屋のひとりごと 3話｜DMMプレミアム", "薬屋のひとりごと", "3話"],
    ["作品 特別編 | DMM TV", "作品", "特別編"],
    ["【推しの子】 第２話 | DMM TV", "【推しの子】", "第２話"],
  ];
  for (const [title, work, episode] of cases) {
    const report = animemoria.report(view(page("dmmtv-titled", { TITLE: title }), dmm));
    assert.deepEqual([report.workTitle, report.episode], [work, episode], title);
  }
});

test("a changed page still reports the video with what is left", () => {
  const broken = [
    [page("dmmtv-structured", { DATA: "{broken" }), dmm],
    [page("dmmtv-titled", { TITLE: "DMM TV" }), dmm],
    [parseHTML("<html><body><video></video></body></html>").document, danime],
  ];
  for (const [document, host] of broken) {
    const report = animemoria.report(view(document, host));
    assert.equal(report.workTitle, undefined);
    assert.equal(report.confidence, 0);
    assert.equal(report.video.width, 640);
  }
  const partial = page("danime", { TITLE: "作品", EPISODE: "", SUBTITLE: "" });
  assert.equal(animemoria.report(view(partial, danime)).confidence, 0.8);
});

test("a paused or finished video is not playing", () => {
  for (const state of [{ paused: true }, { ended: true }]) {
    const document = page("danime", { TITLE: "作品", EPISODE: "第1話" });
    assert.equal(animemoria.report(view(document, danime, state)).playing, false);
  }
});

test("nothing is reported for other sites or pages without a video", () => {
  const document = page("danime");
  assert.equal(animemoria.report(view(document, "example.com")), undefined);
  const empty = parseHTML("<html><body></body></html>").document;
  assert.equal(animemoria.report(view(empty, danime)), undefined);
});

test("events send reports and layout changes are debounced", () => {
  const document = page("danime", { TITLE: "作品", EPISODE: "第1話" });
  const listeners = {};
  const timers = [];
  let now = 0;
  const window = {
    ...view(document, danime),
    performance: { now: () => now },
    setTimeout: (run) => timers.push(run) - 1,
    clearTimeout: (id) => { if (id !== undefined) timers[id] = undefined; },
    addEventListener: (name, run) => { listeners[name] = run; },
  };
  window.document.addEventListener = (name, run) => { listeners[name] = run; };
  const sent = [];
  animemoria.watch(window, (message) => sent.push(message));
  assert.equal(sent.length, 1);

  now = 500;
  listeners.timeupdate();
  assert.equal(sent.length, 1);
  now = 1000;
  listeners.timeupdate();
  listeners.pause();
  assert.equal(sent.length, 3);

  listeners.resize();
  listeners.resize();
  assert.equal(sent.length, 3);
  timers.filter(Boolean).forEach((run) => run());
  assert.equal(sent.length, 4);

  listeners.pagehide();
  assert.equal(sent.at(-1).playing, false);
});
