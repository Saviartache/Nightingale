import assert from 'node:assert/strict';
import test from 'node:test';
import { transform } from '../../assets/obs/geometry.js';

const start = Object.freeze({
  x: 20, y: -30, scaleX: 125, scaleY: 100,
  width: 300, height: 120, zoomX: 1.5, zoomY: 0.5,
});
const original = [20, -30, 125, 100];

test('moving uses the parent zoom, preserves element scale and clamps local offsets', () => {
  assert.deepEqual(transform(start, '', 60, -10), [60, -50, 125, 100]);
  assert.deepEqual(transform(start, '', -20000, 20000), [-7680, 7680, 125, 100]);
});

test('all grips keep their initial transform at the pointer origin', () => {
  for (const grip of ['', 'n', 's', 'w', 'e', 'nw', 'ne', 'sw', 'se']) {
    assert.deepEqual(transform(start, grip, 0, 0), original);
    assert.deepEqual(transform(start, grip, 0, 0, true), original);
  }
});

test('sides move just one edge and ignore motion on the other axis', () => {
  assert.deepEqual(transform(start, 'e', 60, 200), [40, -30, 150, 100]);
  assert.deepEqual(transform(start, 'w', -60, 200), [0, -30, 150, 100]);
  assert.deepEqual(transform(start, 's', 200, 30), [20, 0, 125, 125]);
  assert.deepEqual(transform(start, 'n', 200, -30), [20, -60, 125, 125]);
});

test('corner resizing preserves the current aspect and fixes the opposite corner', () => {
  for (const [grip, x, y] of [['nw', -1, -1], ['ne', 1, -1], ['sw', -1, 1], ['se', 1, 1]]) {
    assert.deepEqual(transform(start, grip, x * 60, y * 24), [20 + x * 20, -30 + y * 24, 150, 120]);
    assert.deepEqual(transform(start, grip, x * 60, -y * 30, true), [20 + x * 20, -30 - y * 30, 150, 75]);
  }
});

test('a one-pixel bar tracks the diagonal projection instead of magnifying vertical noise', () => {
  const bar = { ...start, width: 100, height: 1, zoomX: 1, zoomY: .25, scaleX: 100 };
  assert.deepEqual(transform(bar, 'se', 25, 1), [33, -29, 125, 125]);
  assert.deepEqual(transform(bar, 'se', 25, 1, true), [33, -28, 125, 200]);
  assert.deepEqual(transform(bar, 'n', 0, -.5), [20, -31, 100, 150]);
});

test('offset compensation uses the rounded and clamped scale, never raw pointer motion', () => {
  const narrow = { ...start, width: 200, zoomX: 1, scaleX: 100 };
  assert.deepEqual(transform(narrow, 'e', 1, 0), [21, -30, 101, 100]);
  const wide = { ...start, width: 500, zoomX: 1, scaleX: 100 };
  assert.deepEqual(transform(wide, 'e', 2, 0), [20, -30, 100, 100]);
  assert.deepEqual(transform(wide, 'e', 3, 0), [23, -30, 101, 100]);
  assert.deepEqual(transform(start, 'e', 30000, 0), [720, -30, 1000, 100]);
  assert.deepEqual(transform(start, 'e', -30000, 0), [-76, -30, 5, 100]);
});

test('a corner stops on both axes at the first scale or position limit', () => {
  const shape = { x: 0, y: 0, width: 200, height: 100, zoomX: 1, zoomY: 1, scaleX: 500, scaleY: 250 };
  assert.deepEqual(transform(shape, 'se', 600, 300), [100, 50, 1000, 500]);
  assert.deepEqual(transform(shape, 'nw', 600, 300), [98, 49, 10, 5]);
  assert.deepEqual(transform({ ...shape, x: -7670 }, 'sw', -100, 50), [-7680, 5, 550, 275]);
  assert.deepEqual(transform({ ...shape, y: 7680 }, 'se', 100, 50), [0, 7680, 500, 250]);
});

test('invalid and hidden geometry leaves valid offsets and scales unchanged', () => {
  for (const patch of [{ width: 0 }, { height: NaN }, { zoomX: Infinity }, { zoomY: -1 }, { zoomX: 0 }]) {
    assert.deepEqual(transform({ ...start, ...patch }, 'nw', 40, 30), original);
  }
  assert.deepEqual(transform(start, 'unsupported', 1, 2), original);
  assert.deepEqual(transform(start, '', NaN, 0), original);
  assert.deepEqual(transform(start, 'se', 0, Infinity), original);
});
