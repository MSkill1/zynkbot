import { fixName } from './brandName';

// The same sentences as brand_name_tests in src-tauri/src/lib.rs.
test('every misheard or mistyped form becomes the name', () => {
  for (const wrong of ['Zincbot', 'zincbot', 'ZincBot', 'Zinc bot', 'zinc bot', 'Zinkbot', 'ZinkBot', 'Zink Bot', 'Zyncbot', 'ZyncBot', 'Zync bot',
    'ZingBot', 'Zing bot', 'Sinkbot', 'sink bot', 'ZynkBot', 'Zynk bot', 'Zynk-bot', 'ZYNKBOT', 'SyncBot', 'Sync Bot', 'Syncbot']) {
    expect(fixName(`I could submit ${wrong} to it.`)).toBe('I could submit Zynkbot to it.');
  }
  expect(fixName("ZyncBot's memory, and two Zinkbots")).toBe("Zynkbot's memory, and two Zynkbots");
  expect(fixName('pair with zinc sync, then Zink Link; say hey zinc or Hey, Zync')).toBe('pair with ZynkSync, then ZynkLink; say hey Zynk or Hey, Zynk');
});

test('what is right, or is something else, is left alone', () => {
  for (const same of ['Zynkbot remembers.', 'https://github.com/MSkill1/zynkbot/releases', 'zynkbot_rust/src-tauri', 'logs/zynkbot.log', 'see zynksync.rs and zynklink',
    'ZynkSync and ZynkLink', 'Hey Zynk, what time is it', 'How much zinc is in oysters?', 'the kitchen sink both ways', 'a zinc bottle', 'I wrote a sync bot for Discord']) {
    expect(fixName(same)).toBe(same);
  }
  expect(fixName('')).toBe('');
  expect(fixName(null)).toBe(null);
});

test('spoken words also give up "sync bot"', () => {
  expect(fixName('tell people about sync bot today', true)).toBe('tell people about Zynkbot today');
  expect(fixName('the sync both ways', true)).toBe('the sync both ways');
});
