import { OWN_FILES, OWN_FILES_NOTE, filesFrom, fileListTitle } from './shareNames';

test('this device and another device are named for where the files come from', () => {
  expect(OWN_FILES).toBe('Files from this device');
  expect(OWN_FILES_NOTE).toBe('files you download go here too');
  expect(filesFrom("Dad's phone")).toBe("Files from Dad's phone");
});

test('a device whose name is not known yet is still not called a share', () => {
  expect(filesFrom('')).toBe('Files from another device');
  expect(filesFrom(undefined)).toBe('Files from another device');
});

test("the phone's own Zynkbot folder needs no second name; a named folder shows its name", () => {
  expect(fileListTitle(OWN_FILES, 'ZynkbotShare')).toBe('Files from this device');
  expect(fileListTitle(OWN_FILES, '')).toBe('Files from this device');
  expect(fileListTitle(filesFrom('Desk'), 'Recipes')).toBe('Files from Desk: Recipes');
});

test('none of the names says share or shared', () => {
  for (const s of [OWN_FILES, OWN_FILES_NOTE, filesFrom('X'), fileListTitle(filesFrom('X'), 'Y')]) {
    expect(s).not.toMatch(/shar/i);
  }
});
