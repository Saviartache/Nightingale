import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test, { beforeEach } from 'node:test';

const read = file => readFileSync(new URL('../../assets/obs/' + file, import.meta.url), 'utf8');
const schema = JSON.parse(read('schema.json'));
const defaults = Object.fromEntries(schema.fields.map(field => [field.key, field.default]));

class Element {
  children = [];
  dataset = {};
  style = {
    getPropertyValue(key) { return this[key] ?? ''; },
    setProperty(key, value) { this[key] = value; },
  };
  value = '';
  hidden = false;
  constructor(registry) { this.registry = registry; }
  get id() { return this.identifier; }
  set id(value) {
    this.identifier = value;
    if (this.registry) this.registry['#' + value] = this;
  }
  append(...children) { this.children.push(...children); }
  contains(node) { return this === node || this.children.some(child => child.contains?.(node)); }
  after(...siblings) { this.siblings = siblings; }
  replaceChildren(...children) { this.children = children; }
  add(child) {
    if (!this.children.length) this.value = child.value;
    this.append(child);
  }
  setAttribute(name, value) { this[name] = value; }
  setPointerCapture(id) { this.captured = id; }
  hasPointerCapture(id) { return id === this.captured; }
  releasePointerCapture() { this.captured = null; }
  get valueAsNumber() { return this.value === '' ? NaN : Number(this.value); }
  get validity() {
    const n = this.valueAsNumber;
    return { valid: Number.isInteger(n) && n >= (this.min ?? -Infinity) && n <= (this.max ?? Infinity) };
  }
  click() { if (!this.disabled) return this.onclick(); }
  focus() {}
}

function rectangle(width, height, left = 100, top = 50) {
  return { width, height, left, top, x: left, y: top, right: left + width, bottom: top + height };
}

function frameFixture(dom) {
  const { iframe, '#viewport': viewport, '#stage': stage } = dom.elements;
  Object.assign(stage, { clientWidth: 400, clientHeight: 100 });
  viewport.getBoundingClientRect = () => rectangle(
    parseFloat(viewport.style.width), parseFloat(viewport.style.height), 10, 20,
  );
  iframe.getBoundingClientRect = viewport.getBoundingClientRect;
  const nodes = {};
  for (const [, id] of read('index.html').matchAll(/id="([^"]+)"/g)) {
    nodes[id] = Object.assign(new Element(), { id, getBoundingClientRect: () => rectangle(120, 24) });
  }
  nodes.cover.getBoundingClientRect = () => rectangle(120, 120, 100, 20);
  nodes.progress.getBoundingClientRect = () => rectangle(180, 2, 300, 152);
  nodes.duration.getBoundingClientRect = () => rectangle(40, 20);
  nodes.widget.getBoundingClientRect = () => rectangle(460, 150);
  dom.nodes = nodes;
  nodes.markup.layers = [];
  nodes.markup.hit = () => dom.hit ?? null;
  nodes.markup.zoom = () => [2, .5];
  iframe.contentDocument = {
    getElementById: key => nodes[key],
    elementFromPoint(x, y) {
      dom.hitPoint = [x, y];
      return { closest: () => nodes[dom.hit] ?? null };
    },
  };
  iframe.contentWindow = {
    postMessage(data, origin) {
      assert.equal(origin, 'http://127.0.0.1:6025');
      if (data.type === 'transform') {
        dom.patch = structuredClone(data.patch);
        Object.assign(dom.preview.style, dom.patch);
      } else if (data.type === 'preview') {
        dom.preview = structuredClone(data);
        nodes.markup.hidden = !data.style.customHtml;
        nodes.widget.hidden = data.style.customHtml;
      }
    },
  };
  dom.layout = (rebuild = true) => dom.message({
    source: iframe.contentWindow, origin: location.origin, data: { type: 'layout', rebuild },
  });
}

function fixture(canvas) {
  const elements = {};
  for (const [tag, id] of read('editor.html').matchAll(/<[^>]*\bid="([^"]+)"[^>]*>/g)) {
    const element = Object.assign(new Element(), { id });
    for (const [, key, value] of tag.matchAll(/\b(min|max|value)="(\d+)"/g)) element[key] = Number(value);
    elements['#' + id] = element;
  }
  for (const key of ['main', 'iframe']) elements[key] = new Element();
  const dom = {
    elements, requests: [],
    document: {
      documentElement: {},
      querySelector: key => elements[key],
      querySelectorAll: () => [],
      createElement: () => new Element(elements),
      addEventListener() {},
    },
    fetch: async (url, options) => {
      if (url === '/schema.json') return Response.json(schema);
      if (url === '/api/state') return Response.json({ language: 'en', state: 'stopped', style: defaults });
      dom.requests.push({ url, ...options });
      return new Response(null, { status: dom.fail ? 500 : 204 });
    },
  };
  frameFixture(dom);
  const requestAnimationFrame = callback => { callback(0); return 1; };
  Object.assign(globalThis, {
    window: { requestAnimationFrame, addEventListener(name, callback) { dom[name] = callback; } },
    document: dom.document, fetch: dom.fetch, requestAnimationFrame,
    localStorage: {
      getItem(key) { return key === 'nightingale.obs.canvas' ? JSON.stringify(canvas ?? null) : null; },
      setItem(key, value) { dom.stored = JSON.parse(value); },
    },
    Option: class { constructor(name, value) { this.value = value; } },
    ResizeObserver: class { observe() {} disconnect() {} },
    location: { origin: 'http://127.0.0.1:6025' },
  });
  return dom;
}

let dom;
let el;
async function openEditor(name, canvas) {
  dom = fixture(canvas);
  el = dom.elements;
  await import('../../assets/obs/editor.js?test=' + encodeURIComponent(name));
  el.iframe.onload();
  dom.layout();
}
beforeEach(context => openEditor(context.name));

function section(group) {
  el['#group'].value = group;
  el['#group'].onchange();
  return Object.fromEntries(el['#fields'].children.map(row => {
    assert.ok(row.children[0].textContent);
    const input = row.children[1];
    return [input.id.slice('field-'.length), input];
  }));
}

test('a stopped hidden track opens on demo and returns to live playback when started', () => {
  assert.equal(dom.preview.sample, true);
  dom.message({
    source: el.iframe.contentWindow, origin: location.origin,
    data: { type: 'status', state: 'playing', connected: true, hasTrack: true },
  });
  assert.equal(dom.preview.sample, false);
  assert.equal(el['#sample'].checked, false);
});

test('all fields render and each section can reset independently', () => {
  assert.equal(el.main.hidden, false);
  const fields = Object.keys(schema.groups).flatMap(group => Object.keys(section(group)));
  assert.equal(new Set(fields).size, schema.fields.filter(field => field.group !== 'code').length);
  const { showAlbum } = section('album');
  showAlbum.checked = true;
  showAlbum.oninput();
  const { artistSize } = section('artist');
  artistSize.value = 36;
  artistSize.oninput();
  assert.equal(dom.preview.style.artistSize, 36);
  el['#resetGroup'].click();
  assert.equal(dom.preview.style.artistSize, defaults.artistSize);
  assert.equal(dom.preview.style.showAlbum, true);
  el['#undo'].click();
  assert.deepEqual(dom.preview.style, defaults);
  assert.equal(dom.requests.length, 0);
});

test('HTML and CSS are independently editable and retained when template mode is off', () => {
  el['#example'].click();
  assert.equal(dom.preview.style.customHtml, true);
  assert.match(dom.preview.style.html, /{{title}}/);
  const html = '<div>{{artist}}</div>';
  const css = '#template { color: red }';
  el['#html'].value = html;
  el['#html'].oninput();
  el['#example'].click();
  el['#css'].value = css;
  el['#css'].oninput();
  el['#customHtml'].checked = false;
  el['#customHtml'].onchange();
  assert.deepEqual(dom.preview.style, { ...defaults, html, css });
  el['#undo'].click();
  assert.deepEqual(dom.preview.style, defaults);
});

test('explicit source dimensions are stored and preserved across layout changes', () => {
  const { layout } = section('layout');
  assert.equal(el.iframe.height, 200);
  layout.value = 'top';
  layout.oninput();
  assert.equal(el.iframe.height, 600);
  const height = el['#height'];
  height.value = '480';
  height.oninput();
  height.onchange();
  assert.deepEqual(dom.stored, [800, 480]);
  el['#undo'].click();
  assert.equal(el.iframe.height, 480);
});

function resizeSource(width, height) {
  for (const [field, value] of [[el['#width'], width], [el['#height'], height]]) {
    field.value = String(value);
    field.oninput();
    field.onchange();
    field.onblur();
  }
  dom.layout(false);
}

test('source size accepts and restores small, zero and oversized pixel dimensions', async () => {
  for (const size of [[1, 23], [0, 0], [0, 5000], [9000, 0], [16384, 8192]]) {
    resizeSource(...size);
    assert.deepEqual(dom.stored, size);
    assert.deepEqual([el.iframe.width, el.iframe.height], size);
    await openEditor('restore-' + size, dom.stored);
    assert.deepEqual([el.iframe.width, el.iframe.height], size);
    assert.doesNotMatch(el.iframe.style.transform, /NaN|Infinity/);
  }
});

test('an empty preview suspends selection and dragging until both dimensions are positive', () => {
  el['#layer'].value = 'title';
  el['#layer'].onchange();
  for (const size of [[0, 200], [800, 0], [0, 0]]) {
    resizeSource(...size);
    const { width, height } = el['#viewport'].getBoundingClientRect();
    assert.equal(width * height, 0);
    assert.equal(el['#outline'].hidden, true);
    drag(20, 10);
    assert.equal(el['#layer'].value, 'title');
    assert.deepEqual(dom.preview.style, defaults);
  }
  resizeSource(800, 200);
  assert.equal(el['#outline'].hidden, false);
  drag(20, 10, '', { ctrlKey: true });
  assert.equal(dom.preview.style.titleX, 40);
});

test('invalid source sizes cannot overwrite or restore a canvas', async () => {
  resizeSource(-1, 1.5);
  assert.equal(dom.stored, undefined);
  assert.deepEqual([el.iframe.width, el.iframe.height], [800, 200]);
  for (const size of [[-1, 0], [1, 2.5], [null, 100]]) {
    await openEditor('invalid-' + size, size);
    assert.deepEqual([el.iframe.width, el.iframe.height], [800, 200]);
  }
});

function pointer(dx = 0, dy = 0, options = {}) {
  return {
    button: 0, pointerId: 1, isPrimary: true, clientX: 60 + dx, clientY: 45 + dy,
    target: el['#viewport'], preventDefault() {}, ...options,
  };
}

function drag(dx, dy, grip, options = {}) {
  const viewport = el['#viewport'];
  const target = grip ? el['#outline'].children.find(item => item.dataset.grip === grip) : viewport;
  assert.ok(target);
  viewport.onpointerdown(pointer(0, 0, { target, ...options }));
  viewport.onpointermove(pointer(dx, dy, options));
  if (grip) guides();
  viewport.onpointerup(pointer(dx, dy, options));
  dom.layout(false);
}

test('drag offsets use source pixels and stay within bounds', () => {
  const viewport = el['#viewport'];
  viewport.onpointerdown(pointer());
  viewport.onpointermove(pointer(-40, 45));
  assert.equal(dom.preview.style.x, -80);
  assert.equal(dom.preview.style.y, 90);
  viewport.onpointermove(pointer(4000, -4000));
  assert.equal(dom.preview.style.x, 3840);
  assert.equal(dom.preview.style.y, -3840);
  viewport.onlostpointercapture(pointer());
  viewport.onpointermove?.(pointer());
  assert.equal(dom.preview.style.x, 3840);
});

test('hit selection compensates for widget fit and Alt moves the whole widget', () => {
  dom.hit = 'title';
  dom.nodes.widget.style.setProperty('--scale', '.5');
  drag(20, 5, '', { ctrlKey: true });
  assert.deepEqual(dom.hitPoint, [100, 50]);
  assert.equal(el['#layer'].value, 'title');
  assert.equal(el['#group'].value, 'title');
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 80, titleY: 20 });
  drag(5, -10, '', { altKey: true, ctrlKey: true });
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 80, titleY: 20, x: 10, y: -20 });
});

function guides(x, y) {
  for (const [guide, edge, point] of [[el['#guideX'], 'left', x], [el['#guideY'], 'top', y]]) {
    assert.equal(guide.hidden, point === undefined);
    if (!guide.hidden) assert.equal(guide.style[edge], point + 'px');
  }
}

test('default snapping aligns each axis independently within five display pixels', () => {
  assert.equal(el['#snap'].checked, true);
  dom.hit = 'title';
  const viewport = el['#viewport'];
  guides();
  viewport.onpointerdown(pointer());
  // At half scale the widget center is x=165 and the canvas center is y=50.
  viewport.onpointermove(pointer(80, 25));
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 170, titleY: 50 });
  guides(165);
  viewport.onpointermove(pointer(79, 22));
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 158, titleY: 38 });
  guides(undefined, 50);
  viewport.onpointermove(pointer(82, 22));
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 170, titleY: 38 });
  guides(165, 50);
  viewport.onpointerup(pointer(82, 22));
  guides();
});

test('Ctrl and Meta bypass active guides temporarily and the toggle disables snapping', () => {
  dom.hit = 'title';
  const viewport = el['#viewport'];
  viewport.onpointerdown(pointer());
  for (const modifier of ['ctrlKey', 'metaKey']) {
    viewport.onpointermove(pointer(82, 22));
    guides(165, 50);
    const key = modifier === 'ctrlKey' ? 'Control' : 'Meta';
    viewport.onkeydown({ key, [modifier]: true });
    guides();
    assert.deepEqual(dom.preview.style, { ...defaults, titleX: 164, titleY: 44 });
    viewport.onkeyup({ key });
    guides(165, 50);
    viewport.onpointermove(pointer(82, 22, { [modifier]: true }));
    assert.deepEqual(dom.preview.style, { ...defaults, titleX: 164, titleY: 44 });
    guides();
  }
  viewport.onpointercancel(pointer());
  assert.deepEqual(dom.preview.style, defaults);
  el['#snap'].checked = false;
  el['#snap'].onchange();
  assert.equal(dom.stored, false);
  viewport.onpointerdown(pointer());
  viewport.onpointermove(pointer(82, 22));
  assert.deepEqual(dom.preview.style, { ...defaults, titleX: 164, titleY: 44 });
  guides();
});

test('the whole widget ignores child edges and its canvas guides stay inside the preview', () => {
  const viewport = el['#viewport'];
  dom.hit = 'title';
  viewport.onpointerdown(pointer(0, 0, { altKey: true }));
  viewport.onpointermove(pointer(58, 14));
  assert.deepEqual(dom.preview.style, { ...defaults, x: 116, y: 28 });
  guides();
  viewport.onpointermove(pointer(31, -10));
  assert.deepEqual(dom.preview.style, { ...defaults, x: 70, y: -25 });
  guides(200, 50);
  viewport.onpointermove(pointer(119, -4));
  assert.deepEqual(dom.preview.style, { ...defaults, x: 240, y: 0 });
  guides(399, 99);
  viewport.onlostpointercapture(pointer());
  guides();
});

test('custom HTML snaps to a sibling and skips its moving descendants under parent scaling', () => {
  el['#example'].click();
  const layer = (key, rect) => ({ key, label: key, node: Object.assign(new Element(), { getBoundingClientRect: () => rect }) });
  const parent = layer('a1', rectangle(120, 60));
  const child = layer('a2', rectangle(30, 20, 318, 82));
  const hidden = layer('b2', rectangle(30, 20, 318, 82));
  hidden.node.checkVisibility = () => false;
  parent.node.append(child.node);
  dom.nodes.markup.layers = [parent, child, hidden, layer('b1', rectangle(70, 30, 326, 88))];
  dom.hit = parent.key;
  dom.layout();
  const viewport = el['#viewport'];
  viewport.onpointerdown(pointer());
  viewport.onpointermove(pointer(49, 16));
  assert.deepEqual(dom.preview.style.htmlTransforms, { a1: [53, 76, 100, 100] });
  guides(163, 44);
  viewport.onkeydown({ key: 'Escape' });
  assert.deepEqual(dom.preview.style.htmlTransforms, {});
  guides();
  viewport.onpointerdown(pointer());
  viewport.onpointermove(pointer(49, 16));
  guides(163, 44);
  dom.nodes.markup.layers = [];
  dom.layout();
  guides();
});

test('menu selection reaches overlapping parts, and hiding one stops its drag', () => {
  const menu = el['#layer'];
  menu.value = 'artist';
  menu.onchange();
  dom.hit = 'title';
  drag(5, 2, '', { ctrlKey: true });
  assert.deepEqual(dom.preview.style, { ...defaults, artistX: 10, artistY: 4 });
  const viewport = el['#viewport'];
  viewport.onpointerdown(pointer());
  dom.nodes.artist.hidden = true;
  dom.layout();
  viewport.onpointermove(pointer(10, 4));
  assert.equal(menu.value, '');
  assert.equal(el['#outline'].hidden, true);
  assert.equal(el['#group'].value, 'artist');
  assert.deepEqual(dom.preview.style, { ...defaults, artistX: 10, artistY: 4 });
  drag(10, 4, '', { ctrlKey: true });
  assert.equal(menu.value, 'title');
  menu.value = '';
  menu.onchange();
  drag(2, 1, '', { ctrlKey: true });
  assert.equal(dom.preview.style.x, 4);
  assert.equal(dom.preview.style.y, 2);
});

test('a pointer three display pixels above a thin progress bar selects it and Escape cancels the drag', () => {
  const viewport = el['#viewport'];
  viewport.onpointerdown(pointer(110, 48));
  assert.deepEqual(dom.hitPoint, [320, 146]);
  assert.equal(el['#layer'].value, 'progress');
  viewport.onpointermove(pointer(115, 52, { ctrlKey: true }));
  assert.deepEqual(dom.preview.style, { ...defaults, progressX: 10, progressY: 8 });
  viewport.onkeydown({ key: 'Escape' });
  viewport.onpointermove(pointer(120, 60));
  assert.deepEqual(dom.preview.style, defaults);
  viewport.onkeydown({ key: 'Escape' });
  assert.equal(el['#layer'].value, '');
  assert.equal(el['#outline'].hidden, true);
  viewport.onpointerdown(pointer(110, 46));
  assert.equal(el['#layer'].value, '');
  viewport.onpointerup(pointer(110, 46));
});

test('grips resize the selected element, Shift unlocks axes and reset is local', () => {
  el['#layer'].value = 'cover';
  el['#layer'].onchange();
  drag(15, 15, 'se');
  assert.deepEqual(dom.preview.style, { ...defaults, coverX: 15, coverY: 15, coverScaleX: 125, coverScaleY: 125 });
  el['#resetLayer'].click();
  drag(15, -12, 'se', { shiftKey: true });
  const cover = { ...defaults, coverX: 15, coverY: -12, coverScaleX: 125, coverScaleY: 80 };
  assert.deepEqual(dom.preview.style, cover);
  el['#layer'].value = 'duration';
  el['#layer'].onchange();
  drag(-10, 0, 'w');
  assert.deepEqual(dom.preview.style, { ...cover, durationX: -10, durationScaleX: 150 });
  el['#resetLayer'].click();
  assert.deepEqual(dom.preview.style, cover);
  el['#undo'].click();
  assert.deepEqual(dom.preview.style, defaults);
});

test('custom layer transforms account for parent scaling and survive save, reset and undo', async () => {
  el['#example'].click();
  const key = 'f7a500ca';
  const node = Object.assign(new Element(), { getBoundingClientRect: () => rectangle(120, 60) });
  dom.nodes.markup.layers = [{ key, node, label: 'strong' }];
  dom.hit = key;
  dom.layout();
  drag(10, 5, '', { ctrlKey: true });
  assert.equal(el['#layer'].value, key);
  assert.deepEqual(dom.preview.style.htmlTransforms, { [key]: [10, 20, 100, 100] });
  drag(15, 0, 'e');
  const transforms = { [key]: [18, 20, 125, 100] };
  assert.deepEqual(dom.patch, { htmlTransforms: transforms });
  assert.deepEqual(dom.preview.style.htmlTransforms, transforms);
  assert.equal(dom.requests.length, 0);
  await el['#save'].click();
  assert.deepEqual(JSON.parse(dom.requests[0].body).htmlTransforms, transforms);
  const viewport = el['#viewport'];
  viewport.onkeydown({ key: 'ArrowRight', preventDefault() {} });
  viewport.onkeydown({ key: 'ArrowUp', shiftKey: true, preventDefault() {} });
  assert.deepEqual(dom.preview.style.htmlTransforms, { [key]: [19, 10, 125, 100] });
  guides();
  assert.equal(el['#save'].disabled, false);
  el['#resetLayer'].click();
  assert.deepEqual(dom.preview.style.htmlTransforms, {});
  el['#undo'].click();
  assert.deepEqual(dom.preview.style.htmlTransforms, transforms);
  assert.equal(el['#save'].disabled, true);
});

test('save failures retain the draft and later edits survive an in-flight save', async () => {
  const { accent } = section('progress');
  accent.value = '#64aaff';
  accent.oninput();
  const draft = { ...defaults, autoAccent: false, accent: accent.value };
  dom.fail = true;
  await el['#save'].click();
  assert.equal(el['#save'].disabled, false);
  assert.deepEqual(dom.preview.style, draft);
  dom.fail = false;
  const saving = el['#save'].click();
  el['#reset'].click();
  await saving;
  const { url, method, body } = dom.requests.at(-1);
  assert.equal(url, '/api/style');
  assert.equal(method, 'PUT');
  assert.deepEqual(JSON.parse(body), draft);
  assert.deepEqual(dom.preview.style, defaults);
  el['#undo'].click();
  assert.deepEqual(dom.preview.style, draft);
  assert.equal(el['#save'].disabled, true);
});
