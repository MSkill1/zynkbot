import { checkLine, savedLine, SEAL_EXPLAINED } from './sealedCopy';

const good = { ok: true, kind: 'intact', reason: 'intact', sealed_at: '2026-12-09T20:12:00Z', signer: '1a2b3c4d5e6f7788', title: 'Parking', messages: 14, by_this_device: true };

describe('sealed copy wording', () => {
  test('an unchanged copy says so, with the count and that this device made it', () => {
    const line = checkLine(good);
    expect(line.startsWith('✓ Nothing in it has changed since it was sealed.')).toBe(true);
    expect(line).toContain("by the sealing device's clock");
    expect(line).toContain('14 messages.');
    expect(line.endsWith('This device sealed it.')).toBe(true);
  });

  test('a copy sealed by another device shows the start of its key and never claims it', () => {
    const line = checkLine({ ...good, messages: 1, by_this_device: false });
    expect(line).toContain('1 message.');
    expect(line).toContain('Another device sealed it. Its key begins 1a2b3c4d.');
    expect(line).not.toContain('This device sealed it');
  });

  test('changed text, a changed seal and an unknown file each get their own sentence', () => {
    expect(checkLine({ ok: false, kind: 'changed', reason: 'x' })).toBe('✗ The text was changed after it was sealed. This copy is not what was sealed.');
    expect(checkLine({ ok: false, kind: 'signature', reason: 'x' })).toBe('✗ The seal itself was changed, or another key made it. Do not rely on this copy.');
    expect(checkLine({ ok: false, kind: 'format', reason: 'unknown seal format "zynkbot-seal/99"' })).toBe('✗ This copy cannot be checked: unknown seal format "zynkbot-seal/99".');
    expect(checkLine(null)).toBe('');
  });

  test('the explanation claims only what a seal shows', () => {
    expect(SEAL_EXPLAINED).toContain('only when you press this');
    expect(SEAL_EXPLAINED).toContain('Zynkbot sends it nowhere');
    expect(SEAL_EXPLAINED).not.toMatch(/subpoena|court|proves|cannot be/i);
    // What it does not show is said too (Matt, 2026-12-18): the date is the device's own clock.
    expect(SEAL_EXPLAINED).toContain('It does not prove the date to anyone else. For that, send the file to someone the same day.');
  });

  test('where a saved copy is', () => {
    expect(savedLine({ file_name: 'parking-2026-12-09T20-12-00.zynkseal.json', folder: '/home/x/Documents/Zynkbot/seals' }))
      .toBe('✓ Saved as parking-2026-12-09T20-12-00.zynkseal.json in /home/x/Documents/Zynkbot/seals.');
    expect(savedLine({ file_name: 'a.zynkseal.json' })).toBe('✓ Saved as a.zynkseal.json.');
  });
});
