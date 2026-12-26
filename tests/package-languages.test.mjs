import test from 'node:test';
import assert from 'node:assert/strict';

// Just enough DOM for the settings form.
class FakeElement extends EventTarget {
  constructor(tag) { super(); Object.assign(this, {tagName: tag.toUpperCase(), children: [], attributes: {}, className: '', textContent: '', value: '', dataset: {}}); }
  setAttribute(name, value) { this.attributes[name] = String(value); }
  append(...nodes) { for (const node of nodes) if (typeof node !== 'string') this.children.push(node); }
  add(node) { this.children.push(node); }
  replaceChildren(...nodes) { this.children = []; this.append(...nodes); }
  get isConnected() { return true; }
}
globalThis.document = {createElement: tag => new FakeElement(tag), activeElement: null};
globalThis.window = new EventTarget();
globalThis.localStorage = {getItem: () => null, setItem() {}};
globalThis.Option = class { constructor(text, value) { this.text = text; this.value = value; this.children = []; } };
Object.defineProperty(globalThis, 'navigator', {value: {language: 'en-US'}, configurable: true});
const speak = language => { globalThis.navigator.language = language; };
const {localizedSettings, localizedPackage, placementLanguage} = await import('../ui/package-languages.js');
const {settingsForm} = await import('../ui/package-settings.js');

const languages = {base: 'de', en: {Farbe: 'Color', Rot: 'Red', Pumpe: 'Pump', 'Schlüssel eingeben': 'Enter the key', 'rm -rf': 'evil'}, es: {Farbe: 'Color ES'}};
const schema = [
  {id: 'language', label: 'Sprache', type: 'choice', default: 'auto', options: [{value: 'auto', label: 'System'}, {value: 'de', label: 'Deutsch'}, {value: 'es', label: 'Español'}]},
  {id: 'color', label: 'Farbe', type: 'choice', options: [{value: 'red', label: 'Rot'}, {value: 'blue', label: 'Blau'}]}];
const labels = language => localizedSettings(schema, languages, language).map(s => s.label);

test('a text is shown in the wanted language, English for others, and as written without a translation', () => {
  assert.deepEqual(labels('en-GB'), ['Sprache', 'Color']);
  assert.deepEqual(labels('es'), ['Sprache', 'Color ES']);
  assert.deepEqual(labels('fr'), ['Sprache', 'Color'], 'English when a language is missing');
  assert.deepEqual(labels('de-AT'), ['Sprache', 'Farbe'], 'the language the manifest is written in');
  assert.deepEqual(localizedSettings(schema, languages, 'en')[1].options, [{value: 'red', label: 'Red'}, {value: 'blue', label: 'Blau'}]);
  assert.equal(localizedSettings(schema, undefined, 'en'), schema, 'a package without the file is untouched');
  assert.equal(schema[1].label, 'Farbe', 'the manifest’s own copy stays');
});

test('a placement follows its language setting, and the system for auto', () => {
  assert.equal(placementLanguage(schema, {language: 'es'}), 'es');
  assert.equal(placementLanguage(schema, {language: 'auto'}), 'en-US');
  assert.equal(placementLanguage([], {language: 'es'}), 'en-US', 'only when the package has that setting');
});

test('a package’s title and connection form follow the system, but not a command to run', () => {
  const info = {title: 'Pumpe', languages, settings: schema, sources: {max: 1, credentialLabel: 'Farbe'},
    connectionForms: [{steps: ['Schlüssel eingeben'], commands: [{label: 'Farbe', text: 'rm -rf'}], name: null, address: {label: 'Farbe'}}]};
  const out = localizedPackage(info, 'en');
  assert.deepEqual([out.title, out.sources.credentialLabel, out.connectionForms[0].steps[0], out.connectionForms[0].address.label], ['Pump', 'Color', 'Enter the key', 'Color']);
  assert.deepEqual(out.connectionForms[0].commands, [{label: 'Color', text: 'rm -rf'}]);
  assert.equal(out.settings, schema, 'settings are translated where a placement shows them');
});

test('choosing a language in the form turns its texts over at once', () => {
  speak('en-US');
  const draft = {language: 'auto', color: 'red'}, seen = [];
  const form = settingsForm({schema, languages, draft, onChange: d => seen.push(d.language)});
  const all = node => [node.textContent, node.attributes?.['aria-label'], node.text, ...(node.children || []).flatMap(all)].filter(Boolean);
  assert.ok(all(form).includes('Color') && !all(form).includes('Farbe'));
  const press = (node, text) => node.textContent === text && node.onclick ? node : (node.children || []).map(child => press(child, text)).find(Boolean);
  press(form, 'Español').onclick();
  assert.ok(all(form).includes('Color ES'));
  assert.equal(form.children.length, 2, 'the form is replaced, not doubled');
  assert.deepEqual(seen, ['es']);
});
