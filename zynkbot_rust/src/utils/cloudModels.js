// The lists of cloud models kept up to date from the site (Matt, 2026-12-16; built
// 2026-12-31). The core reads them from the answer to the once-a-day version check and
// checks every name (src-tauri/src/cloud_models.rs). Here they are laid over the lists
// built into this copy, and the one notice of a newer model is worked out.
//
// Two rules the page keeps:
// - `defaultModel` stays the default of this build. It is what the core answers with when
//   a person chose nothing, so the list must go on showing it as the choice.
// - The site's newest model is only ever suggested (`newest`). Nothing switches by itself.

export const PROVIDER_OF_KEY = {
  ANTHROPIC_API_KEY: 'anthropic',
  OPENAI_API_KEY: 'openai',
  XAI_API_KEY: 'xai',
  MISTRAL_API_KEY: 'mistral',
};

/** The built-in providers with the site's list of models where the site sent one. */
export function withSiteLists(builtIn, lists) {
  const from = (lists && lists.providers) || {};
  return builtIn.map((p) => {
    const site = from[PROVIDER_OF_KEY[p.key]];
    if (!site || !Array.isArray(site.models) || site.models.length === 0) return p;
    return { ...p, models: site.models.map(({ id, label }) => ({ id, label })), newest: site.default };
  });
}

/** "GPT-6.3 Astra (most capable, costly)" as a name to say: "GPT-6.3 Astra". */
export const plainName = (label) => String(label || '').replace(/\s*\(.*\)\s*$/, '');

const TOLD = 'zynkbot_newer_model_told';

/** Which newest model each provider's notice was already shown for. */
export function toldAbout() {
  try { return JSON.parse(localStorage.getItem(TOLD) || '{}') || {}; } catch (_) { return {}; }
}

export function markTold(provider, id) {
  try { localStorage.setItem(TOLD, JSON.stringify({ ...toldAbout(), [provider]: id })); } catch (_) {}
}

/**
 * The one newer model to tell the person about, or null. A provider counts when its key is
 * saved, the site names a newest model that this build did not already have as its
 * default, the person is not using it, and they were not told of it before.
 */
export function newerModel(builtIn, lists, keys, told = {}) {
  if (!lists || !keys) return null;
  const sited = withSiteLists(builtIn, lists);
  for (let i = 0; i < sited.length; i++) {
    const p = sited[i];
    const provider = PROVIDER_OF_KEY[p.key];
    if (!p.newest || p.newest === p.defaultModel) continue;
    if (!keys[p.key]) continue;
    const inUse = keys[p.modelKey] || p.defaultModel;
    if (inUse === p.newest || told[provider] === p.newest) continue;
    const labelOf = (id) => ((p.models.find(m => m.id === id) || builtIn[i].models.find(m => m.id === id) || {}).label) || id;
    return { provider, company: p.name, keyName: p.key, modelKey: p.modelKey, id: p.newest, name: plainName(labelOf(p.newest)), inUseName: plainName(labelOf(inUse)) };
  }
  return null;
}
