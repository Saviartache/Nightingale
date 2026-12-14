"use strict";

const assert = require("node:assert/strict");
const { readFileSync } = require("node:fs");
const { join } = require("node:path");
const test = require("node:test");
const { setImmediate: settle } = require("node:timers/promises");
const { Script } = require("node:vm");

const playerScript = new Script(readFileSync(join(__dirname, "../../assets/youtube/player.js"), "utf8"));
const states = { CUED: 5, PLAYING: 1, PAUSED: 2, ENDED: 0 };
const origin = "http://127.0.0.1:4321";
const first = "abcdefghijk";
const second = "zyxwvutsr-q";
const key = "test-only-capability";

async function browser(fragment = key) {
    const location = new URL(origin + "/#" + fragment);
    const nodes = { stage: { hidden: false }, original: { hidden: true }, status: {} };
    const timers = new Map();
    const requests = [], calls = [], scripts = [];
    const window = { addEventListener(event, callback) { this[event] = callback; } };
    const page = {
        window, location, nodes, timers, calls, scripts, requests, hidden: false,
        state: { id: first, generation: 1, commands: [] },
        position: 0, duration: 0,
        reply() { return { ok: true, json: () => this.state }; },
        events() { return requests.map(({ body }) => body.event); },
        async ready(commands = []) {
            window.onYouTubeIframeAPIReady();
            this.state.commands = commands;
            this.options.events.onReady();
            await settle();
            this.state.commands = [];
        },
        async fire(ms) {
            const matching = [...timers].filter(([, delay]) => delay === ms);
            assert.equal(matching.length, 1, "expected exactly one scheduled timer");
            const [callback] = matching[0];
            timers.delete(callback);
            callback();
            await settle();
        },
    };
    class Player {
        constructor(id, options) {
            page.element = id;
            page.options = options;
        }
        getCurrentTime() { return page.position; }
        getDuration() { return page.duration; }
        cueVideoById(id) { calls.push(["cue", id]); }
        seekTo(time, allow) { calls.push(["seek", time, allow]); }
        setVolume(value) { calls.push(["volume", value]); }
        playVideo() { calls.push(["play"]); }
        pauseVideo() { calls.push(["pause"]); }
        stopVideo() { calls.push(["stop"]); }
        destroy() { calls.push(["destroy"]); }
    }
    playerScript.runInNewContext({
        window, location, YT: { Player, PlayerState: states },
        history: { replaceState(_, __, path) { location.href = new URL(path, location); } },
        document: {
            get hidden() { return page.hidden; },
            getElementById: id => nodes[id],
            createElement: tag => ({ tag }),
            head: { append: script => scripts.push({ ...script, page: location.href }) },
        },
        setTimeout(callback, ms) { timers.set(callback, ms); return callback; },
        clearTimeout: callback => timers.delete(callback),
        AbortController, AbortSignal: { timeout: ms => ms },
        async fetch(url, options) {
            if (url === "/watch") {
                assert.equal(page.watch, undefined);
                page.watch = { ...options, page: location.href };
                const lifetime = new Promise((resolve, reject) => {
                    page.disconnect = resolve;
                    options.signal.addEventListener("abort", () => reject(new Error("aborted")));
                });
                return { ok: true, text: () => lifetime };
            }
            const body = JSON.parse(options.body);
            requests.push({ ...options, url, body, page: location.href });
            return page.reply(body);
        },
    });
    await settle();
    return page;
}

test("the capability leaves the address bar before sync or YouTube initialization", async () => {
    const empty = await browser("");
    assert.deepEqual(empty.events(), []);
    assert.equal(empty.nodes.stage.hidden, true);
    assert.equal(empty.scripts.length, 0);
    assert.equal(empty.watch, undefined);

    const page = await browser();
    assert.equal(page.location.href, origin + "/");
    assert.equal(page.watch.page, origin + "/");
    assert.equal(page.watch.method, "POST");
    assert.equal(page.watch.headers["X-Nightingale"], key);
    assert.equal(page.watch.credentials, "omit");
    assert.equal(page.watch.redirect, "error");
    assert.equal(page.watch.cache, "no-store");
    const [init] = page.requests;
    assert.equal(init.page, origin + "/");
    assert.equal(init.url, "/sync");
    assert.equal(init.method, "POST");
    assert.equal(init.headers["X-Nightingale"], key);
    assert.equal(init.headers["Content-Type"], "application/json");
    assert.deepEqual(init.body, { event: "init", generation: 0, position: 0, duration: 0 });
    assert.equal(init.credentials, "omit");
    assert.equal(init.redirect, "error");
    assert.equal(init.cache, "no-store");
    assert.equal(page.scripts[0].page, origin + "/");
    assert.equal(page.scripts[0].src, "https://www.youtube.com/iframe_api");
    await page.ready();
    assert.equal(page.element, "player");
    assert.equal(page.options.videoId, first);
    assert.equal(page.options.playerVars.origin, origin);
    assert.equal(JSON.stringify([page.nodes, page.options, page.scripts]).includes(key), false);
});

test("closing the lifetime connection destroys a hidden player before its next poll", async () => {
    const page = await browser();
    await page.ready([{ action: "play" }]);
    page.hidden = true;
    page.options.events.onStateChange({ data: states.PLAYING });
    await settle();
    assert.deepEqual([...page.timers.values()], [800]);
    page.disconnect();
    await settle();
    assert.deepEqual(page.calls, [["play"], ["destroy"]]);
    assert.deepEqual(page.events(), ["init", "ready", "playing"]);
    assert.equal(page.timers.size, 0);
    assert.equal(page.nodes.stage.hidden, true);
    assert.equal(page.watch.signal.aborted, true);
});

test("ready and polling translate desktop controls and report iframe playback in milliseconds", async () => {
    const page = await browser();
    await page.ready([{ action: "volume", value: 0.756 }, { action: "seek", value: 3045 }, { action: "play" }]);
    const { onStateChange, onAutoplayBlocked } = page.options.events;
    onAutoplayBlocked();
    await settle();
    assert.match(page.nodes.status.textContent, /▶/);
    page.duration = 180.25;
    page.position = 3.045;
    onStateChange({ data: states.PLAYING });
    await settle();
    assert.deepEqual(page.requests.at(-1).body, { event: "playing", generation: 1, position: 3045, duration: 180250 });
    page.state.commands = [{ action: "pause" }];
    await page.fire(800);
    page.state.commands = [{ action: "play" }];
    onStateChange({ data: states.PAUSED });
    await settle();
    page.duration = NaN;
    page.position = -2;
    page.state.commands = [{ action: "stop" }];
    await page.fire(800);
    assert.deepEqual(page.requests.at(-1).body, { event: "position", generation: 1, position: 0, duration: 0 });
    assert.deepEqual(page.events(), ["init", "ready", "blocked", "playing", "position", "paused", "position"]);
    assert.deepEqual(page.calls, [["volume", 76], ["seek", 3.045, true], ["play"], ["pause"], ["play"], ["stop"]]);
});

test("switching drops queued events from the old song and waits for CUED before playing", async () => {
    const page = await browser();
    await page.ready();
    const emit = data => page.options.events.onStateChange({ data });
    page.state = { id: second, generation: 2, commands: [{ action: "play" }] };
    emit(states.PLAYING);
    emit(states.ENDED);
    await settle();
    emit(states.PAUSED);
    assert.deepEqual(page.events(), ["init", "ready", "playing"]);
    assert.deepEqual(page.calls, [["cue", second]]);
    assert.equal(page.nodes.original.href, "https://music.youtube.com/watch?v=" + second);
    emit(states.CUED);
    await settle();
    assert.deepEqual(page.calls, [["cue", second], ["play"]]);
    page.state.commands = [];
    emit(states.PLAYING);
    emit(states.ENDED);
    await settle();
    assert.deepEqual(page.requests.slice(3).map(({ body }) => [body.event, body.generation]),
        [["ready", 2], ["playing", 2], ["ended", 2]]);
    assert.equal(page.scripts.length, 1);
});

test("an early error on a replaced track cannot time out its successor", async () => {
    const page = await browser();
    page.window.onYouTubeIframeAPIReady();
    page.state = { id: second, generation: 2, commands: [] };
    page.options.events.onError();
    await settle();
    assert.deepEqual(page.calls, [["cue", second]]);
    page.options.events.onStateChange({ data: states.CUED });
    await settle();
    assert.deepEqual([...page.timers.values()], [800]);
});

test("load timeout and iframe errors stop polling, keeping the original track link", async () => {
    const stalled = await browser();
    await stalled.fire(20000);
    assert.deepEqual(stalled.events(), ["init", "error"]);
    assert.equal(stalled.nodes.stage.hidden, true);
    const page = await browser();
    await page.ready();
    page.options.events.onError();
    await settle();
    assert.equal(page.events().at(-1), "error");
    assert.equal(page.timers.size, 0);
    assert.equal(page.nodes.original.hidden, false);
    assert.deepEqual(page.calls, [["destroy"]]);
});

test("disconnect tears down once and pagehide sends a final keepalive only for live sessions", async () => {
    const lost = await browser();
    await lost.ready();
    lost.reply = () => ({ ok: false });
    await lost.fire(800);
    lost.window.pagehide();
    assert.deepEqual(lost.events(), ["init", "ready", "position"]);
    assert.equal(lost.timers.size, 0);
    assert.deepEqual(lost.calls, [["destroy"]]);

    const page = await browser();
    await page.ready();
    page.state.commands = [{ action: "play" }];
    page.options.events.onStateChange({ data: states.PAUSED });
    page.window.pagehide();
    page.window.pagehide();
    await settle();
    assert.deepEqual(page.events(), ["init", "ready", "paused", "closed"]);
    assert.equal(page.requests.at(-1).keepalive, true);
    assert.equal(page.watch.signal.aborted, true);
    assert.equal(page.timers.size, 0);
    assert.deepEqual(page.calls, [["destroy"]]);
});
