import { offsetBounds } from './geometry.js';

const preference = 'nightingale.obs.snap';
const radius = 5;

function snapControl(t) {
  const label = document.createElement('label');
  const input = document.createElement('input');
  input.type = 'checkbox';
  input.id = 'snap';
  input.checked = true;
  const unavailable = () => {
    document.querySelector('#feedback').textContent = t(
      'Настройка привязки действует в этой вкладке', 'Snapping preference applies to this tab only',
    );
  };
  try {
    input.checked = localStorage.getItem(preference) !== 'false';
  } catch {
    unavailable();
  }
  input.onchange = () => {
    try {
      localStorage.setItem(preference, String(input.checked));
    } catch {
      unavailable();
    }
  };
  label.append(input, t('Привязка', 'Snapping'));
  return { label, input };
}

function line(viewport, id) {
  const node = document.createElement('div');
  node.id = id;
  node.hidden = true;
  node.setAttribute('aria-hidden', 'true');
  viewport.append(node);
  return node;
}

function visibleBox(node, canvas) {
  if (node.hidden || node.checkVisibility?.({ checkOpacity: true, checkVisibilityCSS: true }) === false) return;
  const rect = node.getBoundingClientRect();
  if (rect.width && rect.height && rect.right > 0 && rect.bottom > 0 &&
      rect.left < canvas.width && rect.top < canvas.height) return rect;
}

// Cache the original distances in source pixels. The pointer always moves relative
// to the initial press, so leaving a guide restores the unsnapped trajectory.
function axis({ moving, targets, canvas, factor }, line, { edge, size, offset, zoom = 1, bounds }) {
  const limit = canvas[size];
  const start = moving[edge];
  const end = start + moving[size];
  const points = [];
  function add(from, to) {
    if (to < 0 || to > limit) return;
    const delta = to - from;
    const local = Math.round(offset + delta / zoom);
    if (local < bounds.min || local > bounds.max) return;
    if (Math.abs((local - offset) * zoom - delta) * factor > 1) return;
    points.push({ delta, to });
  }
  for (const target of targets) {
    const low = target[edge];
    const high = low + target[size];
    add((start + end) / 2, (low + high) / 2);
    add(start, low);
    add(end, high);
    if (target !== canvas) {
      add(start, high);
      add(end, low);
    }
  }
  return delta => {
    let best;
    let distance = delta === 0 ? 0 : radius / factor;
    for (const point of points) {
      const gap = Math.abs(point.delta - delta);
      if (gap > distance || (best && gap === distance)) continue;
      best = point;
      distance = gap;
      if (!gap) break;
    }
    line.hidden = !best;
    if (!best) return delta;
    line.style[edge] = Math.max(0, Math.min(Math.round(best.to * factor), limit * factor - 1)) + 'px';
    return best.delta;
  };
}

export function guides(viewport, t) {
  const { label, input } = snapControl(t);
  const x = line(viewport, 'guideX');
  const y = line(viewport, 'guideY');
  function hide() {
    x.hidden = y.hidden = true;
  }

  function prepare(drag, { frame, root, node, nodes, bounds }) {
    if (!input.checked || drag.grip) return;
    const { factor, values, start } = drag;
    const moving = start ?? root.getBoundingClientRect();
    if (!moving.width || !moving.height) return;
    const canvas = { left: 0, top: 0, width: Number(frame.width), height: Number(frame.height) };
    const targets = [canvas];
    if (node) {
      const widget = visibleBox(root, canvas);
      if (widget) targets.push(widget);
      for (const other of nodes.values()) {
        if (node.contains(other)) continue;
        const box = visibleBox(other, canvas);
        if (box) targets.push(box);
      }
    }
    const scene = { moving, canvas, targets, factor };
    const horizontal = axis(scene, x, {
      edge: 'left', size: 'width', offset: values[0], zoom: start?.zoomX, bounds: node ? offsetBounds : bounds[0],
    });
    const vertical = axis(scene, y, {
      edge: 'top', size: 'height', offset: values[1], zoom: start?.zoomY, bounds: node ? offsetBounds : bounds[1],
    });
    return (dx, dy) => [horizontal(dx), vertical(dy)];
  }
  return { label, prepare, hide };
}
