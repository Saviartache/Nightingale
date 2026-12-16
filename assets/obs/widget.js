"use strict";

const byId = id => document.getElementById(id);
const widget = byId("widget");
const markup = byId("markup");
const image = widget.querySelector("img");
const preview = new URLSearchParams(location.search).has("preview");
const labels = {
  playing: ["Сейчас играет", "Now playing"],
  paused: ["На паузе", "Paused"],
  stopped: ["Остановлено", "Stopped"],
  buffering: ["Загрузка", "Buffering"],
};
const lengths = [
  "width", "padding", "gap", "radius", "coverSize", "coverRadius",
  "borderWidth", "rowGap", "metaGap", "timelineGap",
  "progressHeight", "progressRadius", "shadowBlur",
  "shadowX", "shadowY", "textShadowBlur", "textShadowX", "textShadowY",
];
let snapshot, draft, rendered, status;
let bar, timer, origin;

const textIds = ["title", "artist", "album", "quality", "status", "provider", "time", "duration"];

function placement(style, patch = style) {
  for (const key of ["x", "y", "coverX", "coverY", "progressX", "progressY"]) {
    if (key in patch) document.body.style.setProperty("--" + key, style[key] + "px");
  }
  if (style.customHtml) return;
  for (const id of [...textIds, "cover", "progress"]) {
    if (!(id + "X" in patch || id + "Y" in patch || id + "ScaleX" in patch || id + "ScaleY" in patch)) continue;
    const vars = byId(id).style;
    if (id !== "cover" && id !== "progress") {
      vars.setProperty("--offset", style[id + "X"] + "px, " + style[id + "Y"] + "px");
    }
    vars.setProperty("--stretch", style[id + "ScaleX"] / 100 + ", " + style[id + "ScaleY"] / 100);
  }
}

function typography(style) {
  for (const id of textIds) {
    const key = id === "duration" ? "time" : id;
    const get = name => style[key + name];
    const vars = byId(id).style;
    const family = get("Font") === "inherit" ? style.font : get("Font");
    const face = [get("Italic") ? "italic" : "normal", get("Weight"), get("Size") + "px/1.25", family];
    vars.setProperty("--type", face.join(" ") + ", sans-serif");
    vars.setProperty("--justify", get("Align") === "inherit" ? style.align : get("Align"));
    vars.setProperty("--ink", get("Color"));
    vars.setProperty("--tracking", get("Tracking") + "px");
    vars.setProperty("--case", get("Uppercase") ? "uppercase" : "none");
    vars.setProperty("--space", get("Gap") + "px");
  }
}

function appearance(style) {
  const vars = document.body.style;
  const [vertical, horizontal = "center"] = style.anchor.split("-");
  const axis = { top: "flex-start", left: "flex-start", center: "center", right: "flex-end", bottom: "flex-end" };
  vars.setProperty("--origin", horizontal + " " + vertical);
  vars.setProperty("--horizontal", axis[horizontal]);
  vars.setProperty("--vertical", axis[vertical]);
  for (const key of lengths) vars.setProperty("--" + key, style[key] + "px");
  vars.setProperty("--coverRotation", style.coverRotation + "deg");
  vars.setProperty("--progressWidth", style.progressWidth + "%");
  for (const key of ["opacity", "progressOpacity", "coverOpacity"]) {
    vars.setProperty("--" + key, style[key] / 100);
  }
  for (const key of ["shadow", "textShadow"]) {
    const alpha = Math.round(255 * style[key] / 100).toString(16).padStart(2, "0");
    vars.setProperty("--" + key + "Color", style[key + "Color"] + alpha);
  }
  for (const key of ["font", "align", "background", "progressColor", "borderColor", "titleColor"]) {
    vars.setProperty("--" + key, style[key]);
  }
  byId("custom").textContent = style.customHtml ? "" : style.css;
  placement(style);
  if (style.customHtml) return;
  typography(style);
  widget.dataset.layout = style.layout;
}

function notifyLayout(rebuild) {
  if (preview && window.parent !== window) parent.postMessage({ type: "layout", rebuild }, location.origin);
}

function fit() {
  if (widget.hidden) return;
  const scale = innerWidth && innerHeight
    ? Math.min(1, innerWidth / widget.offsetWidth, innerHeight / widget.offsetHeight)
    : 0;
  widget.style.setProperty("--scale", scale);
  notifyLayout(false);
}

function marquee(scroll) {
  for (const line of widget.querySelectorAll(".line")) {
    line.classList.remove("slide");
    if (!scroll || line.hidden) continue;
    const overflow = line.scrollWidth - line.clientWidth;
    if (overflow <= 0) continue;
    line.style.setProperty("--end", -overflow + "px");
    line.style.setProperty("--interval", Math.max(3, overflow / 30) + "s");
    line.classList.add("slide");
  }
}

function artwork(url) {
  if (image.getAttribute("src") === url) return;
  image.hidden = true;
  byId("record").style.display = "";
  if (url?.startsWith("/cover/")) image.src = url;
  else image.removeAttribute("src");
}

image.onload = () => {
  image.hidden = false;
  byId("record").style.display = "none";
};

function badges({ track, speed, volume, shuffle, streaming, repeat }) {
  Object.assign(widget.dataset, {
    provider: track.provider_id, favorite: track.favorite, volume: Math.round(volume * 100),
    speed, shuffle, streaming, repeat,
  });
}

function metadata({ state, track, language }, style, sample) {
  document.documentElement.lang = language;
  widget.dataset.state = state;
  widget.toggleAttribute("data-sample", sample);
  document.body.style.setProperty("--accent", (style.autoAccent && track.accent) || style.accent);
  byId("cover").hidden = !style.showCover;
  artwork(style.showCover ? track.cover : null);
  byId("status").hidden = !style.showStatus;
  byId("status").lastElementChild.textContent = labels[state][Number(language === "en")];
  byId("provider").hidden = !style.showProvider || !track.provider;
  byId("provider").textContent = track.provider;
  byId("meta").hidden = byId("status").hidden && byId("provider").hidden;
  for (const key of ["Title", "Artist", "Album"]) {
    const line = byId(key.toLowerCase());
    const text = track[line.id];
    line.hidden = !style["show" + key] || !text;
    line.firstElementChild.textContent = text;
  }
  const quality = [track.format?.toUpperCase(), track.quality].filter(Boolean).join(" · ");
  byId("quality").hidden = !style.showQuality || !quality;
  byId("quality").textContent = quality;
}

function timeline(duration, style) {
  byId("progress").hidden = !style.showProgress || !duration;
  byId("rail").hidden = byId("progress").hidden;
  byId("time").hidden = !style.showTime;
  byId("timeline").dataset.align = style.timeAlign === "inherit" ? style.align : style.timeAlign;
  byId("timeline").toggleAttribute("data-single", style.timeMode !== "both" || !duration);
  byId("duration").hidden = !style.showTime || !duration || style.timeMode !== "both";
  byId("duration").textContent = formatTime(duration);
  byId("timeline").hidden = byId("progress").hidden && !style.showTime;
}

function layout(style) {
  const details = byId("details");
  details.hidden = [...details.children].every(child => child.hidden);
  widget.toggleAttribute("data-cover-only", details.hidden);
  marquee(style.scroll);
}

function formatTime(ms) {
  const seconds = Math.floor(ms / 1000);
  const two = n => String(n).padStart(2, "0");
  const minutes = Math.floor(seconds / 60);
  const prefix = minutes >= 60 ? Math.floor(minutes / 60) + ":" + two(minutes % 60) : minutes;
  return prefix + ":" + two(seconds % 60);
}

function stopClock() {
  bar?.cancel();
  clearTimeout(timer);
}

function syncClock({ position_ms, duration_ms: duration, state, speed }, style, sample, reset) {
  const rate = state === "playing" ? speed : 0;
  const now = performance.now();
  const position = sample ? (now + 84000) % duration : position_ms;
  const drift = Math.abs(position - (now - origin) * rate);
  if (!reset && (rate ? drift < 180 : position === rendered.position_ms)) return;
  stopClock();
  origin = now - position / (rate || 1);
  if (style.showProgress && duration) {
    const fill = byId("fill");
    const ratio = Math.min(1, position / duration);
    fill.style.transform = "translateX(" + (ratio * 100 - 100) + "%)";
    if (rate) {
      bar = fill.animate([{ transform: "translateX(-100%)" }, { transform: "translateX(0)" }],
        { duration: duration / rate, iterations: sample ? Infinity : 1, fill: "forwards" });
      bar.currentTime = position / rate;
    }
  }
  if (style.showTime) tick();
  function tick() {
    const elapsed = rate ? (performance.now() - origin) * rate : position;
    const ms = sample ? elapsed % duration : Math.min(duration || Infinity, elapsed);
    const remaining = style.timeMode === "remaining" && duration;
    byId("time").textContent = remaining
      ? "−" + formatTime(Math.ceil((duration - ms) / 1000) * 1000) : formatTime(ms);
    if (rate && (sample || !duration || ms < duration)) {
      const delay = remaining ? (duration - ms) % 1000 || 1000 : 1000 - ms % 1000;
      timer = setTimeout(tick, Math.ceil(delay / rate));
    }
  }
}

function demo(language) {
  return {
    state: "playing", language, duration_ms: 222000, speed: 1,
    volume: .8, shuffle: false, streaming: true, repeat: "off",
    track: {
      title: language === "en" ? "Beyond the Horizon" : "За горизонтом",
      artist: "Aurora Drive", album: "Velvet Hours", provider: "YouTube Music",
      provider_id: "youtube", favorite: true,
      format: "AAC", quality: "128 kbps", cover: null, accent: "#89afff",
    },
  };
}

function same(current, previous) {
  return current === previous || (previous && Object.keys(current).every(key =>
    current[key] === previous[key] ||
    (key === "htmlTransforms" && JSON.stringify(current[key]) === JSON.stringify(previous[key]))));
}

function renderTemplate(item, style, sample, changed) {
  if (changed) {
    artwork(null);
    stopClock();
    document.documentElement.lang = item.language;
    markup.render(item, style, labels[item.state][Number(item.language === "en")], sample);
  }
  if (!sample) {
    markup.clock(item.position_ms, item.duration_ms, formatTime);
  } else if (changed) {
    const tick = () => {
      markup.clock((performance.now() + 84000) % item.duration_ms, item.duration_ms, formatTime);
      timer = setTimeout(tick, 250);
    };
    tick();
  }
}

function render() {
  const style = draft?.style ?? snapshot?.style;
  const sample = preview && (draft?.sample || !snapshot?.track);
  const item = sample ? demo(snapshot?.language ?? "ru") : snapshot;
  if (!style || !item?.track || item.state === "idle" ||
      (style.hidePaused && item.state === "paused") || (style.hideStopped && item.state === "stopped")) {
    widget.hidden = true;
    stopClock();
    artwork(null);
    if (rendered?.style.customHtml) markup.clear();
    if (rendered) {
      byId("custom").textContent = "";
      notifyLayout(true);
    }
    rendered = null;
    return;
  }
  const changed = !same(style, rendered?.style);
  const reset = changed || !same(item.track, rendered?.track) || item.state !== rendered.state ||
    item.language !== rendered.language || item.duration_ms !== rendered.duration_ms ||
    item.speed !== rendered.speed || sample !== rendered.sample;
  widget.hidden = style.customHtml;
  if (changed) appearance(style);
  const updated = reset || item.volume !== rendered.volume || item.shuffle !== rendered.shuffle ||
    item.streaming !== rendered.streaming || item.repeat !== rendered.repeat;
  if (style.customHtml) {
    renderTemplate(item, style, sample, updated);
  } else {
    if (rendered?.style.customHtml) markup.clear();
    if (updated) badges(item);
    if (reset) {
      metadata(item, style, sample);
      timeline(item.duration_ms, style);
      layout(style);
    }
    syncClock(item, style, sample, reset);
  }
  rendered = { ...item, style, sample };
  if (updated) notifyLayout(true);
}

function receive(next) {
  if (next) next.style ??= snapshot?.style;
  snapshot = next;
  if (preview && window.parent !== window) {
    const state = next?.state ?? "idle";
    const hasTrack = Boolean(next?.track);
    const connected = Boolean(next);
    const key = state + hasTrack + connected;
    if (key !== status) {
      parent.postMessage({ type: "status", state, hasTrack, connected }, location.origin);
      status = key;
    }
  }
  render();
}

function connect() {
  const events = new EventSource("/events");
  events.onmessage = event => receive(JSON.parse(event.data));
  events.onerror = () => {
    receive(null);
    if (events.readyState === EventSource.CLOSED) setTimeout(connect, 3000);
  };
}

if (preview) addEventListener("message", event => {
  if (event.origin !== location.origin || event.source !== parent) return;
  if (event.data?.type === "transform" && draft) {
    const { patch } = event.data;
    Object.assign(draft.style, patch);
    if (!rendered) return;
    placement(draft.style, patch);
    if (draft.style.customHtml && patch.htmlTransforms) markup.transform(patch.htmlTransforms);
    notifyLayout(false);
    return;
  }
  if (event.data?.type !== "preview") return;
  draft = event.data;
  render();
});
new ResizeObserver(fit).observe(widget);
addEventListener("resize", fit);
connect();
