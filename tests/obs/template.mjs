import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("../../assets/obs/template.js", import.meta.url), "utf8");
const text = data => ({ nodeType: 3, data });
const tag = (localName, fields, ...childNodes) => ({
  localName, childNodes,
  attributes: Object.entries(fields).map(([name, value]) => ({ name, value })),
});

class Element {
  dataset = {};
  attributes = {};
  childNodes = [];
  style = { setProperty(key, value) { this[key] = value; } };
  attachShadow() { return new Element(); }
  append(...children) { this.childNodes.push(...children); }
  replaceChildren(fragment) { this.childNodes = fragment?.childNodes ?? []; }
  setAttribute(name, value) { this.attributes[name] = value; }
  removeAttribute(name) { delete this[name]; }
}

function fixture(...childNodes) {
  let Template;
  const document = {
    createElement: name => name === "template" ? { content: { childNodes } } : new Element(),
    createDocumentFragment: () => new Element(),
    createTextNode: text,
  };
  runInNewContext(script, {
    HTMLElement: Element, Node: { TEXT_NODE: 3 }, document,
    customElements: { define(_, component) { Template = component; } },
  });
  return new Template();
}

const style = { html: "fragment", css: "strong { color: red }", autoAccent: true };
const track = { title: "<i>Title</i>", artist: "Artist", cover: "/cover/123", accent: "#119966" };
const player = { track, state: "playing", speed: 1.5, volume: .65, duration_ms: 100000 };
const seconds = ms => String(Math.floor(ms / 1000));

test("template updates reuse nodes and keep all metadata as plain text", () => {
  const markup = fixture(
    tag("strong", { class: "name" }, text("{{ artist }} — {{title}}")),
    tag("img", { src: "{{cover}}", alt: "{{title}}" }),
    tag("progress", { value: "{{progress}}", max: "100" }),
    text("{{elapsed}} / {{duration}} · {{remaining}} / {{speed}} · {{volume}}% · {{status}}"),
  );
  markup.render(player, style, "Playing", false);
  markup.clock(22000, 100000, seconds);
  const [name, cover, bar, label] = markup.root.childNodes;
  assert.equal(name.childNodes[0].data, "Artist — <i>Title</i>");
  assert.equal(cover.src, "/cover/123");
  assert.equal(cover.attributes.alt, track.title);
  assert.equal(label.data, "22 / 100 · 78 / 1.5 · 65% · Playing");
  assert.equal(bar.attributes.value, "22");
  assert.equal(markup.root.style["--progress"], "22%");
  assert.equal(markup.root.style["--accent"], track.accent);
  markup.render({ ...player, track: { ...track, cover: null, title: "Next" } }, style, "Paused", false);
  markup.clock(0, 0, seconds);
  assert.equal(name.childNodes[0].data, "Artist — Next");
  assert.equal(cover.hidden, true);
  assert.equal(cover.src, undefined);
  assert.equal(bar.attributes.value, "0");
  markup.clear();
  assert.equal(markup.root.childNodes.length, 0);
  assert.equal(markup.css.textContent, "");
});

test("template rejects active content, event handlers and non-cover URLs", () => {
  const markup = fixture(
    tag("script", {}, text("throw Error()")), tag("iframe", { src: "/" }),
    tag("div", { onclick: "alert()", "data-track": "{{title}}", id: "artist" }),
    tag("img", { src: "https://example.org/", onerror: "alert()", srcset: "/editor" }),
    tag("img", { src: "{{cover}}" }),
  );
  const unsafe = { ...track, cover: "https://example.org/", title: "{{artist}}" };
  markup.render({ ...player, track: unsafe }, style, "Playing", false);
  markup.clock(0, 100000, seconds);
  assert.equal(markup.root.childNodes.length, 3);
  const [div, external, cover] = markup.root.childNodes;
  assert.deepEqual(div.attributes, { "data-track": "{{artist}}", id: "artist" });
  assert.deepEqual(external.attributes, {});
  assert.equal(cover.src, undefined);
  assert.equal(cover.hidden, true);
});
