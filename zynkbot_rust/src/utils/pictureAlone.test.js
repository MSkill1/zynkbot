import { pictureAlone, withPictureRecord, textToSendAgain } from './pictureAlone';

const picture = { isImage: true, base64: 'AAAA', mimeType: 'image/png' };
const notes = { isImage: false, name: 'notes.txt', text: 'hello' };

describe('a picture sent by itself', () => {
  test('one or more pictures and nothing typed is sent', () => {
    expect(pictureAlone('', [picture], undefined, 'sovereign')).toBe(true);
    expect(pictureAlone('   \n', [picture, picture], undefined, 'guardian')).toBe(true);
  });

  test('nothing typed and nothing attached is still nothing to send', () => {
    expect(pictureAlone('', [], undefined, 'sovereign')).toBe(false);
    expect(pictureAlone('', undefined, undefined, 'sovereign')).toBe(false);
  });

  test('words make it an ordinary message', () => {
    expect(pictureAlone('What is this?', [picture], undefined, 'sovereign')).toBe(false);
  });

  test('a document with no words is not sent, with or without a picture beside it', () => {
    expect(pictureAlone('', [notes], undefined, 'sovereign')).toBe(false);
    expect(pictureAlone('', [picture, notes], undefined, 'sovereign')).toBe(false);
  });

  test('not in Child Mode, which checks the words of a message', () => {
    expect(pictureAlone('', [picture], undefined, 'child')).toBe(false);
    expect(pictureAlone('', [picture], undefined, 'Child')).toBe(false);
  });

  test('a message sent again brings its pictures', () => {
    expect(pictureAlone('', [], [picture], 'sovereign')).toBe(true);
    expect(pictureAlone('', [], [], 'sovereign')).toBe(false);
  });
});

describe("the picture's one-line record under the person's turn", () => {
  test('under the words when there are words', () => {
    expect(withPictureRecord('Which is cheapest?', 'A cafe menu.')).toBe('Which is cheapest?\n[Picture: A cafe menu.]');
  });

  test('alone, with no empty first line, when the picture was sent alone', () => {
    expect(withPictureRecord('', 'A cafe menu.')).toBe('[Picture: A cafe menu.]');
    expect(withPictureRecord(undefined, 'A cafe menu.')).toBe('[Picture: A cafe menu.]');
  });
});

describe('a sent message that is sent again', () => {
  test('a picture sent by itself goes out as a picture alone again, not as its record line', () => {
    expect(textToSendAgain('[Picture: A cafe menu.]', [picture])).toBe('');
    expect(textToSendAgain('', [picture])).toBe('');
  });

  test("a message with the person's own words goes out as it stands", () => {
    expect(textToSendAgain('Which is cheapest?\n[Picture: A cafe menu.]', [picture])).toBe('Which is cheapest?\n[Picture: A cafe menu.]');
    expect(textToSendAgain('Which is cheapest?', undefined)).toBe('Which is cheapest?');
  });

  test('without a picture the text is never touched', () => {
    expect(textToSendAgain('[Picture: A cafe menu.]', [])).toBe('[Picture: A cafe menu.]');
  });
});
