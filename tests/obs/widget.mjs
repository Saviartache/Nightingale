import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { runInNewContext } from "node:vm";

const read = file => readFileSync(new URL("../../assets/obs/" + file, import.meta.url), "utf8");
const script = read("widget.js");
const schema = JSON.parse(read("schema.json"));
const defaults = Object.fromEntries(schema.fields.map(field => [field.key, field.default]));
const track = {
  title: "Test <script>", artist: "Artist", album: "Album", provider: "Source",
  provider_id: "local", favorite: false,
  format: "flac", quality: "48 kHz", cover: "/cover/123", accent: "#eeeeee",
};

function fixture(search = "") {
  const dom = {};
  for (const [, id] of read("index.html").matchAll(/id="([^"]+)"/g)) {
    dom[id] = {
      id, dataset: {}, firstElementChild: {}, lastElementChild: {},
      style: { setProperty(key, value) { this[key] = value; } },
      clientWidth: 120, scrollWidth: 120,
      classList: { toggle() {}, add(key) { this[key] = true; }, remove(key) { delete this[key]; } },
      toggleAttribute(key, value) { this[key] = value; },
    };
  }
  const cover = {
    getAttribute(key) { return this[key] ?? null; },
    removeAttribute(key) { delete this[key]; },
  };
  dom.widget.querySelector = () => cover;
  dom.widget.querySelectorAll = () => [dom.title, dom.artist, dom.album];
  dom.details.children = [dom.meta, dom.title, dom.artist, dom.album, dom.quality, dom.timeline];
  dom.fill.animate = (_, options) => dom.animation = { ...options, cancel() { this.stopped = true; } };
  const handlers = {};
  const parent = { postMessage(data) { dom[data.type + "Message"] = data; } };
  const origin = "http://127.0.0.1:6025";
  const context = {
    document: { getElementById: id => dom[id], body: dom.widget, documentElement: {} },
    EventSource: class { static CLOSED = 2; constructor() { dom.sse = this; } },
    ResizeObserver: class { observe() {} },
    addEventListener(type, cb) { handlers[type] = cb; },
    setTimeout(cb, delay) { dom.tick = cb; dom.delay = delay; },
    clearTimeout() { dom.tick = null; },
    performance: { now: () => dom.now },
    URLSearchParams, location: { origin, search }, window: {}, parent,
  };
  dom.now = 0;
  runInNewContext(script, context);
  dom.coverImage = cover;
  dom.resize = (width, height) => {
    context.innerWidth = width;
    context.innerHeight = height;
    handlers.resize();
  };
  dom.send = (options = {}, style = {}) => dom.sse.onmessage({ data: JSON.stringify({
    language: "en", state: "playing", speed: 1, duration_ms: 126000, position_ms: 30000,
    volume: .8, shuffle: false, streaming: false, repeat: "off",
    track, ...options, style: style === null ? undefined : { ...defaults, ...style },
  }) });
  dom.edit = (style, from = origin) => handlers.message({
    origin: from, source: parent, data: { type: "preview", style: { ...defaults, ...style } },
  });
  dom.move = (patch, from = origin) => handlers.message({
    origin: from, source: parent, data: { type: "transform", patch },
  });
  return dom;
}

test("live position follows speed, seeks, pause and buffering without replaying on disconnect", () => {
  const dom = fixture();
  dom.title.scrollWidth = 240;
  dom.send({ speed: 2 });
  assert.equal(dom.title.firstElementChild.textContent, "Test <script>");
  assert.equal(dom.title.style["--end"], "-120px");
  assert.equal(dom.coverImage.src, track.cover);
  assert.equal(dom.widget.style["--accent"], track.accent);
  assert.equal(dom.animation.duration, 63000);
  assert.equal(dom.animation.currentTime, 15000);
  assert.equal(dom.duration.textContent, "2:06");
  dom.now += 500;
  dom.tick();
  assert.equal(dom.time.textContent, "0:31");
  dom.send({ speed: 2, position_ms: 60000 });
  assert.equal(dom.animation.currentTime, 30000);
  dom.send({ state: "paused", position_ms: 62500 }, { timeMode: "remaining" });
  assert.equal(dom.time.textContent, "−1:04");
  assert.equal(dom.animation.stopped, true);
  assert.equal(dom.tick, null);
  dom.send({ duration_ms: 126400 }, { timeMode: "remaining" });
  assert.equal(dom.delay, 400);
  dom.now += dom.delay;
  dom.tick();
  assert.equal(dom.time.textContent, "−1:36");
  dom.send({ state: "buffering", duration_ms: 0 });
  assert.equal(dom.progress.hidden, true);
  assert.equal(dom.duration.hidden, true);
  assert.equal(dom.time.textContent, "0:30");
  dom.sse.onerror();
  assert.equal(dom.widget.hidden, true);
  assert.equal(dom.coverImage.src, undefined);
  dom.send({ position_ms: 3735000, duration_ms: 4000000 });
  assert.equal(dom.time.textContent, "1:02:15");
});

test("a zero-size source and collapsed widget recover a finite scale on resize", () => {
  const dom = fixture("?preview");
  dom.send();
  Object.assign(dom.widget, { offsetWidth: 0, offsetHeight: 0 });
  dom.resize(0, 0);
  assert.equal(dom.widget.style["--scale"], 0);
  Object.assign(dom.widget, { offsetWidth: 400, offsetHeight: 100 });
  dom.resize(200, 100);
  assert.equal(dom.widget.style["--scale"], .5);
});

test("source visibility follows playback, field switches and validated styles", () => {
  const dom = fixture();
  dom.send({ state: "idle", track: null });
  assert.equal(dom.widget.hidden, true);
  dom.send({ state: "stopped" });
  assert.equal(dom.widget.hidden, true);
  dom.send({ state: "paused" }, { hidePaused: true });
  assert.equal(dom.widget.hidden, true);
  dom.send({ state: "paused" }, { showCover: false, showQuality: true, x: -40, anchor: "top-right" });
  assert.equal(dom.widget.hidden, false);
  assert.equal(dom.cover.hidden, true);
  assert.equal(dom.coverImage.src, undefined);
  assert.equal(dom.widget.style["--origin"], "right top");
  assert.equal(dom.widget.style["--x"], "-40px");
  assert.equal(dom.quality.textContent, "FLAC · 48 kHz");
  assert.equal(dom.quality.hidden, false);
  assert.equal(dom.album.hidden, true);
  dom.send({ track: { ...track, cover: "https://example.org/cover" } });
  assert.equal(dom.coverImage.src, undefined);
});

test("preview accepts only same-origin edits and keeps demo data outside the live source", () => {
  const dom = fixture("?preview");
  dom.send({ state: "idle", track: null });
  assert.equal(dom.statusMessage.hasTrack, false);
  assert.equal(dom.widget["data-sample"], true);
  dom.edit({ css: "#title {color:red}" }, "https://example.org");
  assert.equal(dom.custom.textContent, "");
  for (const layout of schema.fields.find(field => field.key === "layout").options) {
    dom.edit({ layout });
    assert.equal(dom.widget.dataset.layout, layout);
  }
  dom.edit({ css: "#title {color:green}" });
  dom.send();
  assert.equal(dom.widget["data-sample"], false);
  assert.equal(dom.custom.textContent, "#title {color:green}");
  assert.equal(dom.statusMessage.hasTrack, true);
});

test("the editor can independently position and style cover, progress and each text line", () => {
  const dom = fixture("?preview");
  dom.send();
  dom.edit({
    font: "Georgia", align: "center", artistFont: "inherit", artistAlign: "inherit",
    titleSize: 28, titleFont: "Verdana", titleItalic: true, titleWeight: 600, titleAlign: "right",
    titleColor: "#facade", titleX: -45, titleY: 20, titleTracking: 5, titleGap: 6,
    artistUppercase: true, timeColor: "#ff0000", coverOpacity: 70, coverRotation: 25,
    progressRadius: 2, progressWidth: 75, progressX: 16, shadowColor: "#ffee00", shadow: 100,
  });
  assert.equal(dom.title.style["--type"], "italic 600 28px/1.25 Verdana, sans-serif");
  assert.equal(dom.title.style["--ink"], "#facade");
  assert.equal(dom.title.style["--offset"], "-45px, 20px");
  assert.equal(dom.title.style["--tracking"], "5px");
  assert.equal(dom.title.style["--space"], "6px");
  assert.equal(dom.title.style["--justify"], "right");
  assert.match(dom.artist.style["--type"], /Georgia/);
  assert.equal(dom.artist.style["--case"], "uppercase");
  assert.equal(dom.artist.style["--justify"], "center");
  assert.equal(dom.time.style["--ink"], "#ff0000");
  assert.equal(dom.duration.style["--ink"], "#ff0000");
  assert.equal(dom.widget.style["--coverOpacity"], .7);
  assert.equal(dom.widget.style["--coverRotation"], "25deg");
  assert.equal(dom.widget.style["--progressRadius"], "2px");
  assert.equal(dom.widget.style["--progressWidth"], "75%");
  assert.equal(dom.widget.style["--progressX"], "16px");
  assert.equal(dom.widget.style["--shadowColor"], "#ffee00ff");
});

test("preview transforms leave playback and sibling geometry intact and match the live source", () => {
  const dom = fixture("?preview");
  dom.send();
  dom.edit({});
  const animation = dom.animation;
  const patch = {
    coverScaleX: 75, coverScaleY: 125, titleScaleX: 120, titleScaleY: 80, titleX: 10,
    progressScaleY: 300, timeX: -16, durationY: 7, durationScaleX: 50,
  };
  dom.move(patch, "https://example.org");
  assert.equal(dom.title.style["--offset"], "0px, 0px");
  dom.move(patch);
  assert.equal(dom.layoutMessage.rebuild, false);
  assert.equal(dom.animation, animation);
  assert.equal(dom.title.style["--offset"], "10px, 0px");
  assert.equal(dom.artist.style["--offset"], "0px, 0px");
  assert.equal(dom.title.style["--stretch"], "1.2, 0.8");
  assert.equal(dom.cover.style["--stretch"], "0.75, 1.25");
  assert.equal(dom.progress.style["--stretch"], "1, 3");
  assert.equal(dom.time.style["--offset"], "-16px, 0px");
  assert.equal(dom.duration.style["--offset"], "0px, 7px");
  assert.equal(dom.duration.style["--stretch"], "0.5, 1");
  dom.send({ position_ms: 45000 }, null);
  const live = fixture();
  live.send({}, patch);
  for (const id of ["cover", "title", "artist", "time", "duration", "progress"]) {
    assert.equal(dom[id].style["--stretch"], live[id].style["--stretch"]);
    assert.equal(dom[id].style["--offset"], live[id].style["--offset"]);
  }
});

test("CSS badges update independently of timing and custom styles clear on disconnect", () => {
  const dom = fixture();
  const style = { css: "#widget {display:flex !important}" };
  dom.send({}, style);
  const animation = dom.animation;
  assert.equal(dom.widget.dataset.provider, "local");
  assert.equal(String(dom.widget.dataset.volume), "80");
  dom.send({ volume: .235, repeat: "all", streaming: true, shuffle: true }, style);
  assert.equal(String(dom.widget.dataset.volume), "24");
  assert.equal(dom.widget.dataset.repeat, "all");
  assert.equal(String(dom.widget.dataset.streaming), "true");
  assert.equal(String(dom.widget.dataset.shuffle), "true");
  assert.equal(dom.animation, animation);
  dom.send({ track: { ...track, favorite: true }, speed: 1.25 }, style);
  assert.equal(String(dom.widget.dataset.favorite), "true");
  assert.equal(String(dom.widget.dataset.speed), "1.25");
  assert.equal(dom.custom.textContent, style.css);
  dom.sse.onerror();
  assert.equal(dom.custom.textContent, "");
});

test("position-only events retain styles until the server supplies a new set", () => {
  const dom = fixture();
  dom.send({}, { titleColor: "#abcdef", css: "#artist {opacity:.5}" });
  dom.send({ position_ms: 75000 }, null);
  assert.equal(dom.widget.hidden, false);
  assert.equal(dom.title.style["--ink"], "#abcdef");
  assert.equal(dom.custom.textContent, "#artist {opacity:.5}");
  assert.equal(dom.time.textContent, "1:15");
  dom.send({}, { titleColor: "#ccbbaa" });
  dom.send({ state: "paused" }, null);
  assert.equal(dom.title.style["--ink"], "#ccbbaa");
  assert.equal(dom.custom.textContent, "");
  dom.sse.onerror();
  dom.send({}, null);
  assert.equal(dom.widget.hidden, true);
});
