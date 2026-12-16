import { controls } from './controls.js';
import { codeEditor } from './code.js';
import { preview } from './preview.js';

const $ = selector => document.querySelector(selector);
const save = $('#save');
const feedback = $('#feedback');
let language = Number(navigator.language?.startsWith('en'));
const t = (ru, en) => language ? en : ru;

function translate() {
  document.documentElement.lang = t('ru', 'en');
  if (!language) return;
  for (const node of document.querySelectorAll('[data-en]')) node.textContent = node.dataset.en;
  for (const node of document.querySelectorAll('[data-en-label]')) {
    node.setAttribute('aria-label', node.dataset.enLabel);
  }
}

function source() {
  const url = $('#url');
  const copy = $('#copy');
  const original = copy.textContent;
  let timeout;
  url.value = location.origin + '/';
  url.onclick = () => url.select();
  copy.onclick = async () => {
    try {
      await navigator.clipboard.writeText(url.value);
      copy.textContent = t('Скопировано', 'Copied');
    } catch {
      url.select();
      copy.textContent = t('Скопируйте URL', 'Copy manually');
    }
    clearTimeout(timeout);
    timeout = setTimeout(() => { copy.textContent = original; }, 2000);
  };
}

function saveControls(schema, style, apply) {
  let saved = { ...style };
  let saving = false;
  const dirty = () => schema.fields.some(({ key }) => style[key] !== saved[key] &&
    (key !== 'htmlTransforms' || JSON.stringify(style[key]) !== JSON.stringify(saved[key])));
  function refresh() {
    const changed = dirty();
    save.disabled = $('#undo').disabled = saving || !changed;
    if (saving) feedback.textContent = t('Сохранение…', 'Saving…');
    else if (changed) feedback.textContent = t('Есть изменения', 'Unsaved changes');
    else feedback.textContent = t('Сохранено', 'Saved');
  }
  $('#undo').onclick = () => apply(saved);
  save.onclick = async () => {
    saving = true;
    refresh();
    const next = { ...style };
    try {
      const response = await fetch('/api/style', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(next),
        signal: AbortSignal.timeout(10000),
      });
      if (!response.ok) throw new Error();
      saved = next;
      saving = false;
      refresh();
    } catch {
      saving = false;
      refresh();
      feedback.textContent = t('Не удалось сохранить', 'Save failed');
    }
  };
  window.addEventListener('beforeunload', event => {
    if (dirty()) {
      event.preventDefault();
      event.returnValue = true;
    }
  });
  document.addEventListener('keydown', event => {
    if ((event.ctrlKey || event.metaKey) && event.code === 'KeyS') {
      event.preventDefault();
      save.click();
    }
  });
  refresh();
  return refresh;
}

function edit(schema, state) {
  const defaults = Object.fromEntries(schema.fields.map(field => [field.key, field.default]));
  const style = { ...defaults, ...state.style };
  function apply(patch, input, transform = false) {
    Object.assign(style, patch);
    sync(patch, input);
    if ('html' in patch || 'css' in patch || 'customHtml' in patch) syncCode();
    refresh();
    send(transform && patch);
  }
  const sync = controls(schema, language, style, apply);
  const syncCode = codeEditor(schema, style, apply);
  const refresh = saveControls(schema, style, apply);
  const send = preview(schema, style, state.state, apply, t);
  $('#reset').disabled = false;
  $('#reset').onclick = () => apply(defaults);
}

async function load(url) {
  const response = await fetch(url, { signal: AbortSignal.timeout(10000) });
  if (!response.ok) throw new Error();
  return response.json();
}

try {
  const [schema, state] = await Promise.all([load('/schema.json'), load('/api/state')]);
  language = Number(state.language === 'en');
  translate();
  $('main').hidden = false;
  source();
  edit(schema, state);
} catch {
  $('main').hidden = true;
  $('#error').hidden = false;
  $('#error').textContent = t(
    'Не удалось загрузить редактор. Проверьте, включён ли сервер OBS в Nightingale, и обновите страницу.',
    'Could not load the editor. Check that the OBS server is enabled in Nightingale and reload the page.',
  );
}
