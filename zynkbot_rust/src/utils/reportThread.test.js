import { lastExchanges, reportFileName, REPORT_EXCHANGES } from './reportThread';

const thread = (n) => {
  const out = [];
  for (let i = 1; i <= n; i += 1) {
    out.push({ role: 'user', content: `question ${i}` });
    out.push({ role: 'assistant', content: `answer ${i}` });
  }
  return out;
};

describe('the conversation a problem report carries', () => {
  test('a short thread goes whole, with no note', () => {
    const text = lastExchanges(thread(3));
    expect(text).toBe('You: question 1\n\nZynkbot: answer 1\n\nYou: question 2\n\nZynkbot: answer 2\n\nYou: question 3\n\nZynkbot: answer 3');
  });

  test('exactly ten exchanges go whole', () => {
    const text = lastExchanges(thread(REPORT_EXCHANGES));
    expect(text.startsWith('You: question 1\n')).toBe(true);
    expect(text).not.toContain('left out');
  });

  test('a long thread gives its last ten exchanges and says so', () => {
    const text = lastExchanges(thread(34));
    expect(text.startsWith('[The last 10 exchanges of 34. The earlier ones are left out.]\n\nYou: question 25\n\nZynkbot: answer 25')).toBe(true);
    expect(text.endsWith('Zynkbot: answer 34')).toBe(true);
    expect(text).not.toContain('question 24');
    expect(text.match(/^You: /gm).length).toBe(10);
  });

  test('an exchange keeps every answer that followed its question', () => {
    const list = thread(11);
    list.splice(2, 0, { role: 'assistant', content: 'a second part of answer 1' });
    list.push({ role: 'assistant', content: 'searched answer 11' });
    const text = lastExchanges(list);
    expect(text).toContain('You: question 2');
    expect(text).not.toContain('a second part of answer 1');
    expect(text.endsWith('Zynkbot: answer 11\n\nZynkbot: searched answer 11')).toBe(true);
  });

  test('nothing to carry gives an empty text', () => {
    expect(lastExchanges([])).toBe('');
    expect(lastExchanges(undefined)).toBe('');
  });

  test('the file is named by the day and the minute', () => {
    expect(reportFileName(new Date(2026, 11, 9, 19, 54))).toBe('zynkbot-report-2026-12-09-1954.txt');
    expect(reportFileName(new Date(2027, 0, 7, 8, 5))).toBe('zynkbot-report-2027-01-07-0805.txt');
  });
});
