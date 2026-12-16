const tags = new Set((
  "article aside header footer main section div span p figure figcaption img picture " +
  "h1 h2 h3 h4 h5 h6 strong b i u em s small sub sup br wbr hr time progress meter " +
  "ul ol li dl dt dd table thead tbody tr th td code pre blockquote mark bdi bdo"
).split(" "));
const attributes = new Set((
  "id class style dir lang role title alt width height hidden value min max low high optimum colspan rowspan"
).split(" "));
const token = /{{\s*([a-z_]+)\s*}}/g;
const baseStyle = `
  :host {
    display: block;
    max-width: 100%;
    width: max-content;
    transform: translate(var(--x), var(--y));
    color: var(--titleColor);
    font: var(--detailSize, 16px)/1.3 var(--font, system-ui), sans-serif;
  }
  :host([hidden]), [hidden] { display: none !important }
  * { box-sizing: border-box }
  img { object-fit: cover; max-width: 100% }
  progress { accent-color: var(--accent) }
`;

function bind(bindings, raw, write) {
  if (!raw.includes("{{")) {
    write(raw);
    return;
  }
  let previous;
  bindings.push(values => {
    const next = raw.replace(token, (_, name) => Object.hasOwn(values, name) ? values[name] ?? "" : "");
    if (previous !== next) write(next);
    previous = next;
  });
}

function cover(image, bindings) {
  let previous;
  bindings.push(({ cover }) => {
    if (cover === previous) return;
    previous = cover;
    image.hidden = !cover;
    if (cover) image.src = cover;
    else image.removeAttribute("src");
  });
}

function hash(path) {
  let value = 2166136261;
  for (let i = 0; i < path.length; i++) value = Math.imul(value ^ path.charCodeAt(i), 16777619);
  return (value >>> 0).toString(16);
}

function layerLabel(source, id) {
  if (id) return (source.localName + "#" + id).slice(0, 52);
  for (const child of source.childNodes) {
    if (child.nodeType !== Node.TEXT_NODE) continue;
    const text = child.data.trim().replace(/\s+/g, " ");
    if (text) return source.localName + " · " + text.slice(0, 40);
  }
  const firstClass = source.getAttribute("class")?.trim().split(/\s+/, 1)[0];
  if (firstClass && !firstClass.includes("{{")) return source.localName + "." + firstClass.slice(0, 40);
  return source.localName;
}

function valid(value) {
  if (!Array.isArray(value) || value.length !== 4) return false;
  for (let i = 0; i < 4; i++) {
    const n = value[i];
    if (!Number.isInteger(n) || (i < 2 ? Math.abs(n) > 7680 : n < 5 || n > 1000)) return false;
  }
  return true;
}

// Individual transform properties leave the template's transform list untouched.
function controller(node) {
  const css = node.style;
  const inline = !["img", "progress", "meter"].includes(node.localName) && getComputedStyle(node).display === "inline";
  const saved = new Map();
  function override(key, value) {
    if (value) {
      if (!saved.has(key)) saved.set(key, [css.getPropertyValue(key), css.getPropertyPriority(key)]);
      css.setProperty(key, value, "important");
    } else if (saved.has(key)) {
      css.setProperty(key, ...saved.get(key));
      saved.delete(key);
    }
  }
  return {
    apply(x = 0, y = 0, w = 100, h = 100) {
      if (x === this.x && y === this.y && w / 100 === this.scaleX && h / 100 === this.scaleY) return;
      const move = x || y;
      const resize = w !== 100 || h !== 100;
      if (inline) override("display", (move || resize) && "inline-block");
      override("translate", move && x + "px " + y + "px");
      override("scale", resize && w / 100 + " " + h / 100);
      this.x = x;
      this.y = y;
      this.scaleX = w / 100;
      this.scaleY = h / 100;
    },
  };
}

class Layers {
  items = [];
  keys = new Map();
  nodes = new Map();
  active = new Map();

  add(source, node, parent) {
    if (["br", "wbr"].includes(node.localName)) return;
    const name = source.getAttribute("id");
    const id = name && !name.includes("{{") ? name : "";
    const path = (this.keys.get(parent) ?? "") + "/" + node.localName + ":" + parent.childElementCount;
    let key = hash(id ? "#" + id : path);
    if (this.nodes.has(key)) key = hash(path);
    while (this.nodes.has(key)) key = (parseInt(key, 16) + 1).toString(16);
    this.items.push({ key, node, label: layerLabel(source, id) });
    this.keys.set(node, key);
    this.nodes.set(key, node);
  }

  update(transforms) {
    const next = new Map();
    for (const [key, value] of Object.entries(transforms ?? {})) {
      if (next.size === 256) break;
      const node = this.nodes.get(key);
      if (!node || !valid(value)) continue;
      next.set(key, this.active.get(key) ?? controller(node));
    }
    for (const [key, edit] of this.active) if (!next.has(key)) edit.apply();
    for (const [key, edit] of next) edit.apply(...transforms[key]);
    this.active = next;
  }
}

// Parse only the user's template, in an inert document. Metadata is never parsed as markup.
function compile(html, root, layers) {
  const parsed = document.createElement("template");
  parsed.innerHTML = html;
  const bindings = [];
  function append(parent, source) {
    if (source.nodeType === Node.TEXT_NODE) {
      const text = document.createTextNode("");
      bind(bindings, source.data, value => { text.data = value; });
      parent.append(text);
      return;
    }
    if (!tags.has(source.localName)) return;
    const element = document.createElement(source.localName);
    layers.add(source, element, parent);
    for (const { name, value } of source.attributes) {
      if (name === "src" && source.localName === "img" && /^{{\s*cover\s*}}$/.test(value)) {
        cover(element, bindings);
      } else if (name === "style") {
        element.style.cssText = value;
      } else if (attributes.has(name) || /^(aria|data)-[\w-]+$/.test(name)) {
        bind(bindings, value, next => element.setAttribute(name, next));
      }
    }
    for (const child of source.childNodes) append(element, child);
    parent.append(element);
  }
  const fragment = document.createDocumentFragment();
  for (const node of parsed.content.childNodes) append(fragment, node);
  root.replaceChildren(fragment);
  return bindings;
}

customElements.define("obs-template", class extends HTMLElement {
  index = new Layers();

  constructor() {
    super();
    const shadow = this.attachShadow({ mode: "closed" });
    const base = document.createElement("style");
    base.textContent = baseStyle;
    this.css = document.createElement("style");
    this.root = document.createElement("main");
    this.root.id = "template";
    shadow.append(base, this.root, this.css);
  }

  clear() {
    this.hidden = true;
    this.html = undefined;
    this.bindings = [];
    this.index = new Layers();
    this.css.textContent = "";
    this.root.replaceChildren();
  }

  get layers() { return this.index.items; }

  transform(transforms) { this.index.update(transforms); }

  hit(x, y) {
    if (this.hidden) return null;
    let node = this.root.getRootNode().elementFromPoint(x, y);
    while (node && node !== this.root) {
      const key = this.index.keys.get(node);
      if (key) return key;
      node = node.parentElement;
    }
    return null;
  }

  zoom(key) {
    let x = 1, y = 1;
    let parent = this.index.nodes.get(key)?.parentElement;
    while (parent && parent !== this.root) {
      const edit = this.index.active.get(this.index.keys.get(parent));
      if (edit) {
        x *= edit.scaleX;
        y *= edit.scaleY;
      }
      parent = parent.parentElement;
    }
    return [x, y];
  }

  render(item, style, status, sample) {
    if (this.html !== style.html) {
      this.index = new Layers();
      this.bindings = compile(style.html, this.root, this.index);
      this.html = style.html;
    }
    if (this.css.textContent !== style.css) {
      if (this.index.active.size) this.transform({});
      this.css.textContent = style.css;
    }
    const { state, speed, volume, streaming, repeat, shuffle, track } = item;
    const cover = sample ? "/icon.svg" : /^\/cover\/[0-9a-f]+$/.test(track.cover) ? track.cover : "";
    const accent = (style.autoAccent && track.accent) || style.accent;
    this.values = {
      ...track, state, status, speed, streaming, repeat, shuffle, cover, accent,
      volume: Math.round(volume * 100), duration_ms: item.duration_ms,
    };
    this.root.dataset.state = state;
    this.root.dataset.provider = track.provider_id;
    this.root.style.setProperty("--accent", accent);
    this.root.style.setProperty("--cover", cover ? 'url("' + cover + '")' : "none");
    this.hidden = false;
    this.transform(style.htmlTransforms);
  }

  clock(position, duration, format) {
    const ms = Math.floor(Math.min(position, duration || Infinity));
    const progress = duration ? Math.round(ms * 10000 / duration) / 100 : 0;
    Object.assign(this.values, {
      position_ms: ms,
      elapsed: format(ms),
      duration: duration ? format(duration) : "",
      remaining: duration ? format(Math.ceil((duration - ms) / 1000) * 1000) : "",
      progress,
    });
    this.root.style.setProperty("--progress", progress + "%");
    for (const update of this.bindings) update(this.values);
  }
});
