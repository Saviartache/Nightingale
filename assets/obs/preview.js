const $ = selector => document.querySelector(selector);
const canvasKey = 'nightingale.obs.canvas';

function restoreCanvas(width, height) {
  try {
    const stored = JSON.parse(localStorage.getItem(canvasKey));
    if (!Array.isArray(stored) || stored.length !== 2 || !stored.every(Number.isInteger)) return false;
    for (const [i, field] of [width, height].entries()) {
      if (stored[i] < field.min || stored[i] > field.max) return false;
    }
    [width.value, height.value] = stored;
    return true;
  } catch {
    return false;
  }
}

function canvas(frame, viewport, t) {
  const stage = $('#stage');
  const width = $('#width');
  const height = $('#height');
  let custom = restoreCanvas(width, height);
  function resize() {
    const w = width.valueAsNumber;
    const h = height.valueAsNumber;
    if (!width.validity.valid || !height.validity.valid) return;
    const scale = Math.min(stage.clientWidth / w, stage.clientHeight / h);
    viewport.style.width = w * scale + 'px';
    viewport.style.height = h * scale + 'px';
    frame.width = w;
    frame.height = h;
    frame.style.transform = 'scale(' + scale + ')';
  }
  for (const field of [width, height]) {
    field.oninput = resize;
    field.onchange = () => {
      if (!width.validity.valid || !height.validity.valid) return;
      custom = true;
      try {
        localStorage.setItem(canvasKey, JSON.stringify([width.valueAsNumber, height.valueAsNumber]));
      } catch {
        $('#feedback').textContent = t('Размер доступен только в этой вкладке', 'Size applies to this tab only');
      }
    };
    field.onblur = () => {
      if (!field.validity.valid) field.value = field === width ? frame.width : frame.height;
      resize();
    };
  }
  $('#backdrop').onchange = event => { viewport.dataset.bg = event.target.value; };
  new ResizeObserver(resize).observe(stage);
  resize();
  return layout => {
    const h = layout === 'top' || layout === 'bottom' ? 600 : 200;
    if (custom || height.valueAsNumber === h) return;
    height.value = h;
    resize();
  };
}

function position(schema, frame, viewport, style, apply) {
  const x = schema.fields.find(item => item.key === 'x');
  const y = schema.fields.find(item => item.key === 'y');
  const limit = (field, n) => Math.min(field.max, Math.max(field.min, Math.round(n)));
  viewport.onpointerdown = event => {
    if (!event.isPrimary || event.button !== 0) return;
    const scale = frame.width / viewport.getBoundingClientRect().width;
    const startX = style.x;
    const startY = style.y;
    viewport.setPointerCapture(event.pointerId);
    viewport.onpointermove = move => {
      if (move.pointerId !== event.pointerId) return;
      apply({
        x: limit(x, startX + (move.clientX - event.clientX) * scale),
        y: limit(y, startY + (move.clientY - event.clientY) * scale),
      });
    };
  };
  viewport.onlostpointercapture = () => { viewport.onpointermove = null; };
}

export function preview(schema, style, initial, apply, t) {
  const frame = $('iframe');
  const viewport = $('#viewport');
  viewport.title = t('Перетащите виджет, чтобы переместить его', 'Drag to move the widget');
  position(schema, frame, viewport, style, apply);
  const fit = canvas(frame, viewport, t);
  fit(style.layout);
  const sample = $('#sample');
  const hidden = state => (state === 'paused' && style.hidePaused) || (state === 'stopped' && style.hideStopped);
  sample.checked = hidden(initial);
  let automatic = sample.checked;
  const status = $('#status');
  const labels = {
    playing: t('Играет', 'Playing'),
    buffering: t('Загрузка', 'Buffering'),
    paused: t('На паузе', 'Paused'),
    stopped: t('Остановлено', 'Stopped'),
  };
  let playback = {};
  function refresh() {
    const { connected, hasTrack, state } = playback;
    if (!connected) status.textContent = t('Подключение…', 'Connecting…');
    else if (!hasTrack || sample.checked) status.textContent = t('Пример', 'Sample');
    else if (hidden(state)) status.textContent = t('Скрыто', 'Hidden');
    else status.textContent = labels[state] ?? '';
  }
  function send() {
    if (automatic && playback.connected && !hidden(playback.state)) automatic = sample.checked = false;
    fit(style.layout);
    frame.contentWindow.postMessage({ type: 'preview', style, sample: sample.checked }, location.origin);
    refresh();
  }
  window.addEventListener('message', event => {
    if (event.origin !== location.origin || event.source !== frame.contentWindow || event.data?.type !== 'status') return;
    playback = event.data;
    if (automatic && playback.connected && !hidden(playback.state)) {
      send();
      return;
    }
    refresh();
  });
  sample.onchange = () => {
    automatic = false;
    send();
  };
  frame.onload = send;
  frame.src = '/?preview';
  return send;
}
