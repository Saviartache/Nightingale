const LIMIT = 7680;
export const offsetBounds = { min: -LIMIT, max: LIMIT };
const MIN = 5;
const MAX = 1000;

function clamp(value, low, high) {
  return Math.max(low, Math.min(high, value));
}

function offset(value) {
  return clamp(Math.round(value), -LIMIT, LIMIT) || 0;
}

function axis(position, scale, size, zoom, side) {
  // Local center displacement per percentage point, with the opposite edge fixed.
  const step = size / (2 * scale) / zoom;
  if (!(step > 0 && Number.isFinite(step))) return null;
  const signed = side * position;
  return {
    shift: side * step,
    min: Math.max(MIN, scale - Math.floor((LIMIT + signed) / step)),
    max: Math.min(MAX, scale + Math.floor((LIMIT - signed) / step)),
  };
}

function resize(start, grip, dx, dy, free) {
  const { x, y, scaleX, scaleY, width, height, zoomX, zoomY } = start;
  const h = grip.includes('w') ? -1 : Number(grip.includes('e'));
  const v = grip.includes('n') ? -1 : Number(grip.includes('s'));
  const a = axis(x, scaleX, width, zoomX, h);
  const b = axis(y, scaleY, height, zoomY, v);
  if (!a || !b) return [x, y, scaleX, scaleY];
  let deltaX = h * dx / width;
  let deltaY = v * dy / height;
  if (h && v && !free) {
    // Project the pointer onto the diagonal in screen space, even for very thin bars.
    const diagonal = Math.hypot(width, height);
    const delta = (h * dx * (width / diagonal) + v * dy * (height / diagonal)) / diagonal;
    const low = Math.max((a.min - scaleX) / scaleX, (b.min - scaleY) / scaleY);
    const high = Math.min((a.max - scaleX) / scaleX, (b.max - scaleY) / scaleY);
    deltaX = deltaY = clamp(delta, low, high);
  }
  const sx = clamp(Math.round(scaleX + scaleX * deltaX), a.min, a.max);
  const sy = clamp(Math.round(scaleY + scaleY * deltaY), b.min, b.max);
  return [offset(x + a.shift * (sx - scaleX)), offset(y + b.shift * (sy - scaleY)), sx, sy];
}

export function transform(start, grip, dx, dy, free = false) {
  const { x, y, scaleX, scaleY, width, height, zoomX, zoomY } = start ?? {};
  if (![x, y, scaleX, scaleY].every(Number.isInteger) ||
      Math.abs(x) > LIMIT || Math.abs(y) > LIMIT ||
      scaleX < MIN || scaleX > MAX || scaleY < MIN || scaleY > MAX) {
    const scale = value => Number.isFinite(value) ? clamp(Math.round(value), MIN, MAX) : 100;
    return [offset(x), offset(y), scale(scaleX), scale(scaleY)];
  }
  if (![width, height, zoomX, zoomY].every(n => Number.isFinite(n) && n > 0) ||
      !Number.isFinite(dx) || !Number.isFinite(dy) || (!dx && !dy)) {
    return [x, y, scaleX, scaleY];
  }
  if (grip === '') return [offset(x + dx / zoomX), offset(y + dy / zoomY), scaleX, scaleY];
  if (typeof grip !== 'string' || !/^(?:[ns][ew]?|[ew])$/.test(grip)) return [x, y, scaleX, scaleY];
  return resize(start, grip, dx, dy, free);
}
