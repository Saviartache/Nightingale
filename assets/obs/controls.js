function element(tag, attributes = {}) {
  return Object.assign(document.createElement(tag), attributes);
}

function numberField(field, change) {
  const { min, max, step = 1, unit = 'px' } = field;
  const range = element('input', { type: 'range', min, max, step });
  const number = element('input', { type: 'number', min, max, step });
  const set = value => {
    range.value = value;
    if (number.valueAsNumber !== value) number.value = value;
  };
  range.oninput = () => {
    number.value = range.value;
    change(range.valueAsNumber);
  };
  number.oninput = () => {
    if (number.value && number.validity.valid) {
      range.value = number.value;
      change(number.valueAsNumber);
    }
  };
  number.onblur = () => set(range.valueAsNumber);
  return { elements: [range, number, element('small', { textContent: unit })], set };
}

function colorField(change) {
  const picker = element('input', { type: 'color' });
  const hex = element('input', { maxLength: 7 });
  const set = value => { hex.value = picker.value = value; };
  picker.oninput = () => {
    hex.value = picker.value;
    change(picker.value);
  };
  hex.oninput = () => {
    if (!/^#?[\da-f]{6}$/i.test(hex.value)) return;
    picker.value = '#' + hex.value.slice(-6);
    change(picker.value);
  };
  hex.onblur = () => set(picker.value);
  return { elements: [picker, hex], set };
}

function control(field, options, language, change) {
  if (field.type === 'number') return numberField(field, change);
  if (field.type === 'color') return colorField(change);
  const toggle = field.type === 'boolean';
  const input = toggle ? element('input', { type: 'checkbox' }) : element('select');
  if (!toggle) {
    for (const value of field.options) input.add(new Option(options[value]?.[language] ?? value, value));
  }
  const property = toggle ? 'checked' : 'value';
  input.oninput = () => change(input[property]);
  return { elements: [input], set: value => { input[property] = value; } };
}

export function controls(schema, language, style, apply) {
  const group = document.querySelector('#group');
  const container = document.querySelector('#fields');
  const setters = new Map();
  for (const [key, names] of Object.entries(schema.groups)) group.add(new Option(names[language], key));

  function render(field) {
    const name = (schema.labels[field.label] ?? field.label)[language];
    const row = element('div', { className: 'field ' + field.type });
    const id = 'field-' + field.key;
    const label = element('label', { textContent: name, htmlFor: id });
    const { elements, set } = control(field, schema.options, language, value => {
      const patch = { [field.key]: value };
      if (field.key === 'accent') patch.autoAccent = false;
      apply(patch, field.key);
    });
    elements[0].id = id;
    elements[1]?.setAttribute('aria-label', name);
    row.append(label, ...elements);
    container.append(row);
    set(style[field.key]);
    setters.set(field.key, set);
  }
  group.onchange = () => {
    setters.clear();
    container.replaceChildren();
    for (const field of schema.fields) if (field.group === group.value) render(field);
    container.scrollTop = 0;
  };
  group.onchange();
  document.querySelector('#resetGroup').onclick = () => {
    const fields = schema.fields.filter(field => field.group === group.value);
    apply(Object.fromEntries(fields.map(field => [field.key, field.default])));
  };
  return (patch, input) => {
    for (const [key, value] of Object.entries(patch)) {
      if (key !== input) setters.get(key)?.(value);
    }
  };
}
