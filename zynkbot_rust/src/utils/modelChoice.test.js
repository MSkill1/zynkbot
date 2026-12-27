// A chosen on-device model whose file is gone is never replaced by a cloud model without
// the person's word (KI-176, 2026-12-10).
import { goneDeviceModel, tellOnceThatItIsGone, DEVICE_MODEL_GONE } from './modelChoice';

const cloud = { id: 'anthropic', type: 'api' };
const other = { id: '/models/user/Other.gguf', model_type: 'local' };
const mine = '/models/user/Sophro.gguf';

test('a model file that is still listed is left alone', () => {
  expect(goneDeviceModel(mine, [{ id: mine, type: 'local' }, cloud])).toBeNull();
});

test('a choice that is not a model file is not this case', () => {
  expect(goneDeviceModel('anthropic', [cloud])).toBeNull();
  expect(goneDeviceModel('local', [cloud])).toBeNull();
  expect(goneDeviceModel(null, [cloud])).toBeNull();
});

test('gone, with another model on the device: that one may take its place', () => {
  expect(goneDeviceModel(mine, [other, cloud])).toBe('another');
});

test('gone, with only cloud models left: the choice stays and nothing is switched', () => {
  expect(goneDeviceModel(mine, [cloud, { id: 'custom', type: 'api' }])).toBe('none');
  expect(goneDeviceModel('C:\\models\\Sophro.GGUF', [])).toBe('none');
  expect(DEVICE_MODEL_GONE).toMatch(/Nothing is sent to a cloud model/);
});

test('the notice is shown once in a run', () => {
  expect(tellOnceThatItIsGone()).toBe(true);
  expect(tellOnceThatItIsGone()).toBe(false);
});
