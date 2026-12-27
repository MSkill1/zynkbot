import { localModelLine } from './localModelLine';

describe('the line under a model file on the Current Model page', () => {
  test('it says private first, and still says offline and slower', () => {
    const line = localModelLine('2.5 GB');
    expect(line.startsWith('Private:')).toBe(true);
    expect(line).toMatch(/runs on this device/);
    expect(line).toMatch(/offline/);
    expect(line).toMatch(/slower/);
    expect(line.endsWith(' · 2.5 GB')).toBe(true);
  });

  test('with no size known it ends after "slower"', () => {
    expect(localModelLine('')).toMatch(/slower$/);
    expect(localModelLine(undefined)).toMatch(/slower$/);
  });

  test('it does not promise that nothing leaves the device: a web search sends its words out', () => {
    expect(localModelLine('2.5 GB')).not.toMatch(/nothing leaves/i);
  });
});
