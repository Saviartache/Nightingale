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

// Parse only the user's template, in an inert document. Metadata is never parsed as markup.
function compile(html, root) {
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
    this.css.textContent = "";
    this.root.replaceChildren();
  }

  render(item, style, status, sample) {
    if (this.html !== style.html) {
      this.bindings = compile(style.html, this.root);
      this.html = style.html;
    }
    if (this.css.textContent !== style.css) this.css.textContent = style.css;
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
