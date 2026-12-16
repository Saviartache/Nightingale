import { transform } from './geometry.js';

const $ = selector => document.querySelector(selector);
const parts = ['X', 'Y', 'ScaleX', 'ScaleY'];
const identity = [0, 0, 100, 100];
const builtin = ['cover', 'status', 'provider', 'title', 'artist', 'album', 'quality', 'time', 'progress', 'duration'];
const selector = builtin.map(id => '#' + id).join(',');

function toolbar(viewport, t) {
  const bar = document.createElement('div');
  bar.className = 'bar layers';
  const label = document.createElement('label');
  label.htmlFor = 'layer';
  label.textContent = t('Элемент', 'Element');
  const menu = document.createElement('select');
  menu.id = 'layer';
  const reset = document.createElement('button');
  reset.id = 'resetLayer';
  reset.textContent = t('Сбросить положение и размер', 'Reset position and size');
  bar.append(label, menu, reset);
  const help = document.createElement('p');
  help.textContent = t(
    'Тяните за край или угол. Shift позволяет менять пропорции, Alt перемещает весь виджет.',
    'Drag an edge or corner to resize. Hold Shift to change proportions or Alt to move the whole widget.',
  );
  $('#stage').after(bar, help);
  viewport.tabIndex = 0;
  viewport.setAttribute('aria-label', t('Предпросмотр. Стрелки перемещают элемент.', 'Preview. Arrow keys move the element.'));
  const outline = document.createElement('div');
  outline.id = 'outline';
  outline.hidden = true;
  for (const grip of ['nw', 'n', 'ne', 'e', 'se', 's', 'sw', 'w']) {
    const handle = document.createElement('i');
    handle.dataset.grip = grip;
    handle.style.cursor = grip + '-resize';
    outline.append(handle);
  }
  viewport.append(outline);
  return { menu, reset, outline };
}

function layers(doc, schema, t, custom) {
  if (custom) return doc.getElementById('markup').layers ?? [];
  if (doc.getElementById('widget').hidden) return [];
  return builtin.map(key => ({
    key, node: doc.getElementById(key),
    label: key === 'duration' ? t('Длительность', 'Duration') : t(...schema.groups[key]),
  })).filter(item => !item.node.hidden);
}

function contains(node, x, y, margin = 0) {
  const box = node.getBoundingClientRect();
  return box.width && box.height && x >= box.left - margin && x <= box.right + margin &&
    y >= box.top - margin && y <= box.bottom + margin;
}

function hit(doc, custom, x, y, scale) {
  if (custom) return doc.getElementById('markup').hit(x, y);
  const id = doc.elementFromPoint(x, y)?.closest(selector)?.id;
  if (id) return id;
  if (contains(doc.getElementById('progress'), x, y, 4 / scale)) return 'progress';
  return '';
}

function measure(doc, key, node, custom, values) {
  const [x, y, scaleX, scaleY] = values;
  const { width, height } = node.getBoundingClientRect();
  const fit = Number(doc.getElementById('widget').style.getPropertyValue('--scale')) || 1;
  const [zoomX, zoomY] = custom ? doc.getElementById('markup').zoom(key) : [fit, fit];
  return { x, y, scaleX, scaleY, width, height, zoomX, zoomY };
}

function bindInteraction(viewport, { begin, read, write, select }) {
  let drag;
  viewport.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0 || drag) return;
    drag = begin(event);
    if (!drag) return;
    viewport.focus({ preventScroll: true });
    viewport.setPointerCapture(event.pointerId);
  };
  viewport.onpointermove = event => {
    if (!drag || drag.event.pointerId !== event.pointerId) return;
    const { event: down, factor, values, grip, start } = drag;
    const dx = (event.clientX - down.clientX) / factor;
    const dy = (event.clientY - down.clientY) / factor;
    write(start ? transform(start, grip, dx, dy, event.shiftKey) : [values[0] + dx, values[1] + dy]);
  };
  viewport.onpointerup = viewport.onlostpointercapture = event => {
    if (drag?.event.pointerId === event.pointerId) drag = null;
  };
  viewport.onpointercancel = event => {
    if (!drag || drag.event.pointerId !== event.pointerId) return;
    write(drag.values);
    drag = null;
  };
  viewport.onkeydown = event => {
    if (event.key === 'Escape') {
      if (drag) viewport.onpointercancel(drag.event);
      else select('');
      return;
    }
    const delta = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!delta || drag) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    write(read().map((value, i) => i > 1 ? value : Math.max(-7680, Math.min(7680, value + delta[i] * step))));
  };
  return () => { drag = null; };
}

export function selection(schema, frame, viewport, style, apply, t) {
  const { menu, reset, outline } = toolbar(viewport, t);
  const bounds = ['x', 'y'].map(key => schema.fields.find(field => field.key === key));
  const scale = () => viewport.getBoundingClientRect().width / frame.width;
  const nodes = new Map();
  let selected = '', pinned = false;

  function read() {
    if (!selected) return [style.x, style.y];
    if (style.customHtml) return style.htmlTransforms[selected] ?? identity;
    return parts.map(part => style[selected + part]);
  }

  function write(values) {
    if (!selected) {
      values = bounds.map(({ min, max }, i) => Math.min(max, Math.max(min, Math.round(values[i]))) || 0);
    }
    if (read().every((value, i) => value === values[i])) return;
    if (!selected) apply({ x: values[0], y: values[1] });
    else if (!style.customHtml) apply(Object.fromEntries(parts.map((part, i) => [selected + part, values[i]])));
    else {
      const htmlTransforms = { ...style.htmlTransforms };
      if (identity.every((value, i) => value === values[i])) delete htmlTransforms[selected];
      else if (!htmlTransforms[selected] && Object.keys(htmlTransforms).length >= 256) {
        $('#feedback').textContent = t('Лимит в 256 элементов HTML', 'Limit of 256 HTML elements');
        return;
      } else htmlTransforms[selected] = values;
      apply({ htmlTransforms });
    }
  }

  function draw() {
    reset.disabled = read().every((value, i) => value === identity[i]);
    const rect = nodes.get(selected)?.getBoundingClientRect();
    outline.hidden = !rect?.width || !rect.height;
    if (outline.hidden) return;
    const factor = scale();
    for (const key of ['left', 'top', 'width', 'height']) outline.style[key] = rect[key] * factor + 'px';
  }

  const observer = new ResizeObserver(draw);
  function select(key, { fromMenu = false, openSection = true } = {}) {
    selected = menu.value = nodes.has(key) ? key : '';
    pinned = fromMenu;
    observer.disconnect();
    observer.observe(viewport);
    if (selected) observer.observe(nodes.get(selected));
    const group = $('#group');
    const section = selected === 'duration' ? 'time' : selected || 'layout';
    if (openSection && !style.customHtml && group.value !== section) {
      group.value = section;
      group.onchange();
    }
    draw();
  }

  function begin(event) {
    const doc = frame.contentDocument;
    if (!doc?.getElementById('widget') || !menu.children.length) return;
    const rect = viewport.getBoundingClientRect();
    const factor = rect.width / frame.width;
    const x = (event.clientX - rect.left) / factor;
    const y = (event.clientY - rect.top) / factor;
    const grip = event.target.dataset.grip || '';
    if (event.altKey || (pinned && !selected)) select('');
    else if (!grip && !(pinned && selected && contains(nodes.get(selected), x, y))) {
      select(hit(doc, style.customHtml, x, y, factor));
    }
    const values = read();
    const start = selected && measure(doc, selected, nodes.get(selected), style.customHtml, values);
    return { event, factor, values, grip, start };
  }

  const stop = bindInteraction(viewport, { begin, read, write, select });
  menu.onchange = () => select(menu.value, { fromMenu: true });
  reset.onclick = () => write(identity);
  return (rebuild = true) => {
    if (!rebuild) return draw();
    const items = layers(frame.contentDocument, schema, t, style.customHtml);
    if (menu.children.length && items.length === nodes.size &&
        items.every(item => nodes.get(item.key) === item.node)) return draw();
    const current = nodes.get(selected);
    nodes.clear();
    for (const { key, node } of items) nodes.set(key, node);
    menu.replaceChildren(new Option(t('Весь виджет', 'Whole widget'), ''),
      ...items.map(({ key, label }) => new Option(label, key)));
    menu.value = selected;
    if (current !== nodes.get(selected)) {
      stop();
      select(selected, { fromMenu: pinned && nodes.has(selected), openSection: false });
    } else draw();
  };
}
