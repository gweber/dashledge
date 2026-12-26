// A package's manifest texts in the user's language, from the `languages.json` beside its
// widget.json (package-core/src/languages.rs): {base, de: {text: translation}, …}.
// Settings follow the placement's own language when the package has a `language` setting;
// everything without a placement, such as the title, follows the system.

export const systemLanguage = () => globalThis.navigator?.language || 'en';

// The language a placement shows: its `language` setting, unless that's "auto" or missing.
export function placementLanguage(schema = [], values = {}) {
  const setting = schema?.find(s => s.id === 'language' && s.type === 'choice'), chosen = setting && values?.[setting.id];
  return /^[a-z]{2,3}(-[a-z0-9]{2,4})?$/i.test(chosen || '') ? chosen : systemLanguage();
}

// The table for a language: its own, its base language's (`de-AT` → `de`), none when the
// manifest is written in it, else English. Null leaves the manifest's texts as they are.
function tableFor(languages, language) {
  if (!languages?.base) return null;
  const tag = String(language || '').toLowerCase(), short = tag.split('-')[0];
  for (const want of [tag, short, 'en']) {
    if (languages.base === want) return null;
    if (Object.hasOwn(languages, want)) return languages[want];
  }
  return null;
}
const translator = (languages, language) => {
  const table = tableFor(languages, language);
  return table && (text => typeof text === 'string' && Object.hasOwn(table, text) ? table[text] : text);
};
// A copy with the named texts translated.
const texts = (object, keys, t) => {
  const out = {...object};
  for (const key of keys) if (typeof out[key] === 'string') out[key] = t(out[key]);
  return out;
};

export function localizedSettings(schema = [], languages, language) {
  const t = translator(languages, language);
  if (!t) return schema;
  return schema.map(setting => ({...texts(setting, ['label', 'help'], t),
    ...(setting.options ? {options: setting.options.map(option => texts(option, ['label'], t))} : {})}));
}

const LABELS = ['label', 'addressLabel', 'addressPlaceholder', 'credentialLabel', 'usernameLabel'];
const FIELD = ['label', 'placeholder', 'hint'];
// A package as Rust lists it, with every text outside its settings in the system's
// language. Its settings keep the manifest's texts: a placement may show another language.
// A setup command's text is left alone, since the user runs it.
export function localizedPackage(info, language = systemLanguage()) {
  const t = translator(info?.languages, language);
  if (!t) return info;
  const out = texts(info, ['title', 'description'], t);
  if (info.sources) {
    out.sources = texts(info.sources, LABELS, t);
    if (info.sources.types) out.sources.types = info.sources.types.map(type => texts(type, LABELS, t));
  }
  if (info.connectionForms) out.connectionForms = info.connectionForms.map(form => {
    const next = texts(form, ['typeLabel', 'intro', 'pairingPrompt'], t);
    if (form.steps) next.steps = form.steps.map(t);
    if (form.link) next.link = texts(form.link, ['label'], t);
    if (form.commands) next.commands = form.commands.map(command => texts(command, ['label', 'note'], t));
    for (const key of ['name', 'address', 'username', 'credential']) if (form[key]) next[key] = texts(form[key], FIELD, t);
    if (form.snmp?.privacy) next.snmp = {...form.snmp, privacy: texts(form.snmp.privacy, FIELD, t)};
    return next;
  });
  return out;
}
