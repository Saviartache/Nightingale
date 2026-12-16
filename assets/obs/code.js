const example = `<div style="display:flex;align-items:center;gap:14px;padding:12px;background:#191919;color:white;font:16px system-ui">
  <img src="{{cover}}" alt="" width="90" height="90">
  <div>
    <strong>{{title}}</strong>
    <div>{{artist}}</div>
    <small>{{elapsed}} / {{duration}}</small>
    <div><progress max="100" value="{{progress}}"></progress></div>
  </div>
</div>`;

export function codeEditor(schema, style, apply) {
  const tabs = document.querySelectorAll('nav button');
  for (const button of tabs) {
    button.onclick = () => {
      for (const tab of tabs) {
        tab.setAttribute('aria-pressed', tab === button);
        document.getElementById(tab.dataset.panel).hidden = tab !== button;
      }
      document.querySelector('main').dataset.panel = button.dataset.panel;
    };
  }
  const html = document.querySelector('#html');
  const css = document.querySelector('#css');
  const mode = document.querySelector('#customHtml');
  const insert = document.querySelector('#example');
  const hint = document.querySelector('#customHint');
  mode.onchange = () => apply({ customHtml: mode.checked });
  for (const area of [html, css]) {
    area.maxLength = schema.fields.find(field => field.key === area.id).maxLength;
    area.oninput = () => apply({ [area.id]: area.value });
  }
  insert.onclick = () => {
    apply({ html: example, customHtml: true });
    html.focus();
  };
  function sync() {
    if (html.value !== style.html) html.value = style.html;
    if (css.value !== style.css) css.value = style.css;
    mode.checked = style.customHtml;
    hint.hidden = !style.customHtml;
    insert.disabled = Boolean(style.html.trim());
  }
  sync();
  if (style.customHtml) document.querySelector('[data-panel="markup"]').click();
  return sync;
}
