import { transform, offsetBounds } from './geometry.js';
import { guides } from './guides.js';

const $ = selector => document.querySelector(selector);
const parts = ['X', 'Y', 'ScaleX', 'ScaleY'];
const identity = [0, 0, 100, 100];
const builtin = ['cover', 'status', 'provider', 'title', 'artist', 'album', 'quality', 'time', 'progress', 'duration'];
const selector = builtin.map(id => '#' + id).join(',');

function toolbar(viewport, snap, t) {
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
  bar.append(label, menu, snap.label, reset);
  const help = document.createElement('p');
  help.textContent = t(
    'Тяните за край или угол. Shift меняет пропорции, Alt двигает весь виджет, Ctrl или ⌘ отключает привязку.',
    'Drag an edge or corner to resize. Shift changes proportions, Alt moves the widget, Ctrl or ⌘ disables snapping.',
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
  const { left, top, width, height } = node.getBoundingClientRect();
  const fit = Number(doc.getElementById('widget').style.getPropertyValue('--scale')) || 1;
  const [zoomX, zoomY] = custom ? doc.getElementById('markup').zoom(key) : [fit, fit];
  return { x, y, scaleX, scaleY, left, top, width, height, zoomX, zoomY };
}

function bindInteraction(viewport, { begin, read, write, select, snap }) {
  let drag;
  function stop() {
    drag = null;
    snap.hide();
  }
  viewport.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0 || drag) return;
    drag = begin(event);
    if (!drag) return;
    viewport.focus({ preventScroll: true });
    viewport.setPointerCapture(event.pointerId);
  };
  function move(event) {
    const { values, grip, start } = drag;
    let { dx, dy } = drag;
    if (drag.align) {
      if (event.ctrlKey || event.metaKey) snap.hide();
      else [dx, dy] = drag.align(dx, dy);
    }
    write(start ? transform(start, grip, dx, dy, event.shiftKey) : [values[0] + dx, values[1] + dy]);
  }
  viewport.onpointermove = event => {
    if (!drag || drag.event.pointerId !== event.pointerId) return;
    drag.dx = (event.clientX - drag.event.clientX) / drag.factor;
    drag.dy = (event.clientY - drag.event.clientY) / drag.factor;
    move(event);
  };
  viewport.onpointerup = viewport.onlostpointercapture = event => {
    if (drag?.event.pointerId === event.pointerId) stop();
  };
  viewport.onpointercancel = event => {
    if (!drag || drag.event.pointerId !== event.pointerId) return;
    write(drag.values);
    stop();
  };
  function modifier(event) {
    if (drag?.align && drag.dx !== undefined && (event.key === 'Control' || event.key === 'Meta')) move(event);
  }
  viewport.onkeyup = modifier;
  viewport.onkeydown = event => {
    if (event.key === 'Escape') {
      if (drag) viewport.onpointercancel(drag.event);
      else select('');
      return;
    }
    if (drag) return modifier(event);
    const delta = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[event.key];
    if (!delta) return;
    event.preventDefault();
    const step = event.shiftKey ? 10 : 1;
    const { min, max } = offsetBounds;
    write(read().map((value, i) => i > 1 ? value : Math.max(min, Math.min(max, value + delta[i] * step))));
  };
  return stop;
}

export function selection(schema, frame, viewport, style, apply, t) {
  const snap = guides(viewport, t);
  const { menu, reset, outline } = toolbar(viewport, snap, t);
  const bounds = ['x', 'y'].map(key => schema.fields.find(field => field.key === key));
  const scale = rect => frame.width > 0 && frame.height > 0 ? rect.width / frame.width : 0;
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
    const factor = rect?.width && rect.height && scale(viewport.getBoundingClientRect());
    outline.hidden = !factor;
    if (!factor) return;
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
    const factor = scale(rect);
    if (!factor) return;
    const x = (event.clientX - rect.left) / factor;
    const y = (event.clientY - rect.top) / factor;
    const grip = event.altKey ? '' : event.target.dataset.grip || '';
    if (event.altKey || (pinned && !selected)) select('');
    else if (!grip && !(pinned && selected && contains(nodes.get(selected), x, y))) {
      select(hit(doc, style.customHtml, x, y, factor));
    }
    const values = read();
    const node = nodes.get(selected);
    const start = node && measure(doc, selected, node, style.customHtml, values);
    const root = doc.getElementById(style.customHtml ? 'markup' : 'widget');
    const drag = { event, factor, values, grip, start };
    drag.align = snap.prepare(drag, { frame, root, node, nodes, bounds });
    return drag;
  }

  const stop = bindInteraction(viewport, { begin, read, write, select, snap });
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
