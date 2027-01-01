// The lists of cloud models from the site, laid over the built-in ones, and the one notice
// of a newer model (2026-12-31). Every key here is made up.
import { withSiteLists, newerModel, plainName, toldAbout, markTold } from './cloudModels';

const BUILT_IN = [
  { name: 'Anthropic (Claude)', key: 'ANTHROPIC_API_KEY', modelKey: 'ANTHROPIC_MODEL', defaultModel: 'claude-sonnet-5-5',
    models: [{ id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' }, { id: 'claude-haiku-5-5', label: 'Claude Haiku 5.5 (fast, low cost)' }] },
  { name: 'OpenAI (GPT)', key: 'OPENAI_API_KEY', modelKey: 'OPENAI_MODEL', defaultModel: 'gpt-6.2-sol',
    models: [{ id: 'gpt-6.2-sol', label: 'GPT-6.2 Sol (everyday)' }] },
];
const SITE = { checked: '2027-01-01', providers: {
  anthropic: { default: 'claude-sonnet-6', models: [
    { id: 'claude-sonnet-6', label: 'Claude Sonnet 6 (everyday)', price: [2, 2.5, 0.1, 10] },
    { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5', price: null },
  ] },
} };

beforeEach(() => localStorage.clear());

test("the site's list replaces a company's built-in list, and the default of this build stays", () => {
  const [a, o] = withSiteLists(BUILT_IN, SITE);
  expect(a.models.map(m => m.id)).toEqual(['claude-sonnet-6', 'claude-sonnet-5-5']);
  expect(a.models[0]).toEqual({ id: 'claude-sonnet-6', label: 'Claude Sonnet 6 (everyday)' });
  expect(a.defaultModel).toBe('claude-sonnet-5-5');
  expect(a.newest).toBe('claude-sonnet-6');
  // A company the site sent nothing for is untouched.
  expect(o).toBe(BUILT_IN[1]);
  // No lists at all, or an empty one: the built-in lists as they are.
  expect(withSiteLists(BUILT_IN, null)).toEqual(BUILT_IN);
  expect(withSiteLists(BUILT_IN, { providers: { anthropic: { default: 'x', models: [] } } })[0]).toBe(BUILT_IN[0]);
});

test('a newer model is told of when the key is saved and another model is in use', () => {
  const keys = { ANTHROPIC_API_KEY: 'sk-ant-made-up' };
  expect(newerModel(BUILT_IN, SITE, keys)).toEqual({
    provider: 'anthropic', company: 'Anthropic (Claude)', keyName: 'ANTHROPIC_API_KEY', modelKey: 'ANTHROPIC_MODEL',
    id: 'claude-sonnet-6', name: 'Claude Sonnet 6', inUseName: 'Claude Sonnet 5.5',
  });
  // A model chosen by hand that has left the site's list is named from the built-in list.
  expect(newerModel(BUILT_IN, SITE, { ...keys, ANTHROPIC_MODEL: 'claude-haiku-5-5' }).inUseName).toBe('Claude Haiku 5.5');
  // And one neither list knows by its own name.
  expect(newerModel(BUILT_IN, SITE, { ...keys, ANTHROPIC_MODEL: 'claude-opus-3' }).inUseName).toBe('claude-opus-3');
});

test('nothing is told without a key, when the newest is already in use, or a second time', () => {
  expect(newerModel(BUILT_IN, SITE, {})).toBeNull();
  expect(newerModel(BUILT_IN, SITE, { OPENAI_API_KEY: 'sk-made-up' })).toBeNull();
  expect(newerModel(BUILT_IN, SITE, { ANTHROPIC_API_KEY: 'k', ANTHROPIC_MODEL: 'claude-sonnet-6' })).toBeNull();
  expect(newerModel(BUILT_IN, null, { ANTHROPIC_API_KEY: 'k' })).toBeNull();
  expect(newerModel(BUILT_IN, SITE, null)).toBeNull();
  // The site naming the default this build already has is no news.
  const same = { providers: { anthropic: { default: 'claude-sonnet-5-5', models: SITE.providers.anthropic.models } } };
  expect(newerModel(BUILT_IN, same, { ANTHROPIC_API_KEY: 'k' })).toBeNull();
  // Told once: the mark is kept, and a later, newer model is told of again.
  markTold('anthropic', 'claude-sonnet-6');
  expect(toldAbout()).toEqual({ anthropic: 'claude-sonnet-6' });
  expect(newerModel(BUILT_IN, SITE, { ANTHROPIC_API_KEY: 'k' }, toldAbout())).toBeNull();
  const later = { providers: { anthropic: { default: 'claude-sonnet-7', models: [{ id: 'claude-sonnet-7', label: 'Claude Sonnet 7' }] } } };
  expect(newerModel(BUILT_IN, later, { ANTHROPIC_API_KEY: 'k' }, toldAbout()).name).toBe('Claude Sonnet 7');
});

test('a name is said without the words in brackets', () => {
  expect(plainName('GPT-6.3 Astra (most capable, costly)')).toBe('GPT-6.3 Astra');
  expect(plainName('Claude Sonnet 6')).toBe('Claude Sonnet 6');
  expect(plainName(undefined)).toBe('');
});
