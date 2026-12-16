import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("../../assets/obs/template.js", import.meta.url), "utf8");
const text = data => ({ nodeType: 3, data });
const tag = (localName, fields, ...childNodes) => ({
  localName, childNodes,
  getAttribute: name => fields[name] ?? null,
  attributes: Object.entries(fields).map(([name, value]) => ({ name, value })),
});

class Element {
  constructor(localName) { this.localName = localName; }
  dataset = {};
  attributes = {};
  childNodes = [];
  style = {
    setProperty(key, value, priority) { this[key] = value; this[key + "Priority"] = priority; },
    getPropertyValue(key) { return this[key] ?? ""; },
    getPropertyPriority(key) { return this[key + "Priority"] ?? ""; },
  };
  get childElementCount() { return this.childNodes.filter(node => node.localName).length; }
  attachShadow() { return this.shadow = new Element(); }
  getRootNode() { return this.parentElement?.getRootNode() ?? this; }
  append(...children) {
    for (const child of children) child.parentElement = this;
    this.childNodes.push(...children);
  }
  replaceChildren(fragment) {
    this.childNodes = [];
    if (fragment) this.append(...fragment.childNodes);
  }
  setAttribute(name, value) { this.attributes[name] = value; }
  removeAttribute(name) { delete this[name]; }
}

function fixture(...childNodes) {
  let Template;
  const document = {
    createElement: name => name === "template" ? { content: { childNodes } } : new Element(name),
    createDocumentFragment: () => new Element(),
    createTextNode: text,
  };
  runInNewContext(script, {
    HTMLElement: Element, Node: { TEXT_NODE: 3 }, document,
    getComputedStyle: node => ({ display: ["strong", "span"].includes(node.localName) ? "inline" : "block" }),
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

test("nested layers preserve user transforms, bindings and hit targets during edits and resets", () => {
  const markup = fixture(tag("div", { id: "song" },
    tag("strong", { style: "transform:rotate(15deg)" }, text("{{title}}")),
    tag("span", {}, text("{{elapsed}}")),
    tag("img", { src: "{{cover}}" }),
    tag("progress", { value: "{{progress}}" }),
  ));
  markup.render(player, style, "Playing", false);
  const [song, title, time, cover, bar] = markup.layers;
  assert.equal(song.label, "div#song");
  assert.equal(title.label, "strong · {{title}}");
  assert.equal(cover.node.localName, "img");
  assert.equal(bar.node.localName, "progress");
  const transforms = {
    [song.key]: [0, 0, 200, 125],
    [title.key]: [12, -9, 150, 100],
    [time.key]: [0, 0, 110, 125],
    [cover.key]: [8, 24, 50, 50],
    [bar.key]: [-2, 0, 200, 125],
  };
  const edited = { ...style, htmlTransforms: transforms };
  markup.render(player, edited, "Playing", false);
  markup.clock(18000, 100000, seconds);
  assert.deepEqual([...markup.zoom(title.key)], [2, 1.25]);
  assert.deepEqual([...markup.zoom(song.key)], [1, 1]);
  assert.equal(title.node.style.translate, "12px -9px");
  assert.equal(title.node.style.scale, "1.5 1");
  assert.equal(title.node.style.display, "inline-block");
  assert.equal(title.node.style.cssText, "transform:rotate(15deg)");
  assert.equal(cover.node.style.translate, "8px 24px");
  assert.equal(cover.node.src, "/cover/123");
  assert.equal(time.node.childNodes[0].data, "18");
  assert.equal(bar.node.attributes.value, "18");
  markup.shadow.elementFromPoint = (x, y) => x === 20 && y === 5 ? title.node : markup.root;
  assert.equal(markup.hit(20, 5), title.key);
  assert.equal(markup.hit(0, 0), null);
  transforms[title.key] = [21, 12, 150, 100];
  delete transforms[time.key];
  markup.transform(transforms);
  assert.equal(title.node.style.translate, "21px 12px");
  assert.equal(markup.layers[1].node, title.node);
  assert.equal(time.node.style.display, "");
  assert.equal(time.node.style.scale, "");
  markup.render(player, style, "Playing", false);
  assert.equal(title.node.style.display, "");
  assert.equal(title.node.style.translate, "");
  assert.equal(title.node.style.scale, "");
  assert.equal(title.node.style.cssText, "transform:rotate(15deg)");
  assert.deepEqual([...markup.zoom(title.key)], [1, 1]);
  markup.clear();
  assert.equal(markup.layers.length, 0);
  assert.equal(markup.hit(20, 5), null);
});

test("layer keys survive new metadata, whitespace and relocation of literal IDs", () => {
  const song = tag("div", { id: "song" },
    tag("span", {}, text("{{artist}}")), text(" "), tag("span", {}, text("{{title}}")));
  const a = fixture(song, tag("div", { id: "song" }));
  a.render(player, style, "Playing", false);
  const keys = new Set(a.layers.map(layer => layer.key));
  assert.equal(keys.size, 4);
  for (const key of keys) assert.match(key, /^[0-9a-f]{1,16}$/);
  const title = a.layers[2];
  const b = fixture(text("\n"), tag("aside", {}, song));
  const moved = { ...style, htmlTransforms: { [title.key]: [40, 0, 150, 150] } };
  b.render(player, moved, "Playing", false);
  assert.equal(b.layers[3].node.style.translate, "40px 0px");
  b.render({ ...player, track: { ...track, title: "Next" } }, { ...moved, html: "new" }, "Paused", false);
  b.clock(0, 100000, seconds);
  assert.equal(b.layers[3].key, title.key);
  assert.equal(b.layers[3].node.childNodes[0].data, "Next");
  assert.equal(b.layers[3].node.style.scale, "1.5 1.5");
});

test("direct edits restore declarations and reject malformed or excessive transforms", () => {
  const markup = fixture(...Array.from({ length: 257 }, () => tag("div", {})));
  markup.render(player, style, "Playing", false);
  const { key, node } = markup.layers[0];
  node.style.setProperty("translate", "50% 10px", "important");
  node.style.setProperty("scale", "2", "");
  const direct = value => markup.transform({ [key]: value });
  direct([-7680, 7680, 5, 1000]);
  assert.equal(node.style.translate, "-7680px 7680px");
  assert.equal(node.style.scale, "0.05 10");
  for (const invalid of [[-7681, 0, 5, 100], [4, 0, 4, 10], [0, 0, 1001, 5], [1.2, 0, 5, 5],
    [0, 1, 1], [1, , 50, 50], null, ["3", 5, 90, 90]]) {
    direct(invalid);
    assert.equal(node.style.translate, "50% 10px");
    assert.equal(node.style.getPropertyPriority("translate"), "important");
    assert.equal(node.style.scale, "2");
    assert.equal(node.style.getPropertyPriority("scale"), "");
  }
  markup.transform(Object.fromEntries(markup.layers.map(layer => [layer.key, [10, 10, 100, 100]])));
  assert.equal(markup.layers.filter(({ node }) => node.style.translate === "10px 10px").length, 256);
});
