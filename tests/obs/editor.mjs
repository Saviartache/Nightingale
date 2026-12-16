import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test, { beforeEach } from 'node:test';

const read = file => readFileSync(new URL('../../assets/obs/' + file, import.meta.url), 'utf8');
const schema = JSON.parse(read('schema.json'));
const defaults = Object.fromEntries(schema.fields.map(field => [field.key, field.default]));

class Element {
  children = [];
  dataset = {};
  style = {};
  value = '';
  append(...children) { this.children.push(...children); }
  replaceChildren() { this.children = []; }
  add(child) {
    if (!this.children.length) this.value = child.value;
    this.append(child);
  }
  setAttribute(name, value) { this[name] = value; }
  get valueAsNumber() { return this.value === '' ? NaN : Number(this.value); }
  get validity() { return { valid: this.valueAsNumber >= this.min && this.valueAsNumber <= this.max }; }
  click() { if (!this.disabled) return this.onclick(); }
  focus() {}
}

function fixture() {
  const elements = {};
  for (const [, id] of read('editor.html').matchAll(/id="([^"]+)"/g)) {
    elements['#' + id] = Object.assign(new Element(), { id });
  }
  for (const key of ['main', 'iframe']) elements[key] = new Element();
  Object.assign(elements['#width'], { min: 64, value: 800, max: 7680 });
  Object.assign(elements['#height'], { min: 64, value: 200, max: 4320 });
  const dom = {
    elements, requests: [],
    document: {
      documentElement: {},
      querySelector: key => elements[key],
      querySelectorAll: () => [],
      createElement: () => new Element(),
      addEventListener() {},
    },
    fetch: async (url, options) => {
      if (url === '/schema.json') return Response.json(schema);
      if (url === '/api/state') return Response.json({ language: 'en', state: 'stopped', style: defaults });
      dom.requests.push({ url, ...options });
      return new Response(null, { status: dom.fail ? 500 : 204 });
    },
  };
  elements.iframe.contentWindow = {
    postMessage(data, origin) {
      assert.equal(origin, 'http://127.0.0.1:6025');
      dom.preview = structuredClone(data);
    },
  };
  Object.assign(globalThis, {
    window: { addEventListener(name, callback) { dom[name] = callback; } }, document: dom.document, fetch: dom.fetch,
    localStorage: { getItem() { return null; }, setItem(key, value) { dom.stored = JSON.parse(value); } },
    Option: class { constructor(name, value) { this.value = value; } },
    ResizeObserver: class { observe() {} },
    location: { origin: 'http://127.0.0.1:6025' },
  });
  return dom;
}

let dom;
let el;
beforeEach(async context => {
  dom = fixture();
  el = dom.elements;
  await import('../../assets/obs/editor.js?test=' + encodeURIComponent(context.name));
  el.iframe.onload();
});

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

test('drag offsets use source pixels and stay within bounds', () => {
  const viewport = el['#viewport'];
  viewport.getBoundingClientRect = () => ({ width: 400 });
  viewport.setPointerCapture = () => {};
  viewport.onpointerdown({ button: 0, pointerId: 1, isPrimary: true, clientX: 50, clientY: 75 });
  viewport.onpointermove({ pointerId: 1, clientX: 10, clientY: 120 });
  assert.equal(dom.preview.style.x, -80);
  assert.equal(dom.preview.style.y, 90);
  viewport.onpointermove({ pointerId: 1, clientX: 4000, clientY: -4000 });
  assert.equal(dom.preview.style.x, 3840);
  assert.equal(dom.preview.style.y, -3840);
  viewport.onlostpointercapture();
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
