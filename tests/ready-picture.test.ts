import { expect, test } from 'bun:test';
import { makeDocumentApi } from '../src-ui/model/api';
import { CaptureFonts } from '../src-ui/runtime/capture_fonts';
import { readyPicture } from '../src-ui/runtime/ready_picture';

function fixture() {
  const state = { version: 4, instance: 'A', draws: 0, models: 0, textures: 0, change: () => {} };
  const fonts = new CaptureFonts();
  const draw = () => readyPicture({
    fonts,
    models: async () => { state.models++; await Bun.sleep(1); },
    textures: async () => { state.textures++; await Bun.sleep(1); },
    call: command => {
      if (command.op === 'version') return JSON.stringify(state);
      if (command.op === 'picture') {
        expect(state.models).toBeGreaterThan(0);
        expect(state.textures).toBe(state.models);
        state.draws++;
        state.change();
        return '{"ok":true,"ticket":1}';
      }
      if (command.op === 'picture_poll') return '{"ok":true,"image":{"name":"main","data":"pixels","mediaType":"image/png"}}';
      throw Error(command.op);
    },
  }, 'main', {}, AbortSignal.timeout(1000));
  return { state, fonts, draw };
}

test('chat and SDK wait for models, textures and newly requested fonts, ignoring duplicate idle events', async () => {
  const { state, fonts, draw } = fixture();
  const api = makeDocumentApi('A', () => { throw Error('unexpected direct ticket'); }, draw);
  state.change = () => {
    if (state.draws === 1) {
      fonts.update(1);
      setTimeout(() => fonts.update(0, ['Inter']), 5);
    } else fonts.update(0, ['Inter']);
  };
  const chat = await api.picture!('main');
  expect(state.draws).toBe(2);
  expect(await draw()).toEqual(chat);
  expect(state.draws).toBe(3);
  expect(state.models).toBe(2);
});

test('a crossed commit repeats readiness and reports the revision actually captured', async () => {
  const { state, draw } = fixture();
  state.change = () => { if (state.draws === 1) state.version++; };
  expect((await draw()).version).toBe(5);
  expect(state.models).toBe(2);
  expect(state.textures).toBe(2);
});

test('an unseen reinstall rejects matching versions and continuous changes stop after three draws', async () => {
  const { state, draw } = fixture();
  state.change = () => { state.instance = 'B'; };
  await expect(draw()).rejects.toThrow('replaced');
  state.change = () => { state.version++; };
  await expect(draw()).rejects.toThrow('kept changing');
  expect(state.draws).toBe(4);
});

test('replacement ends a pending texture wait without starting a ticket', async () => {
  const life = new AbortController();
  let entered!: () => void;
  const started = new Promise<void>(resolve => { entered = resolve; });
  const task = readyPicture({
    call: command => {
      expect(command.op).toBe('version');
      return '{"version":4,"instance":"A"}';
    },
    fonts: new CaptureFonts(),
    models: async () => {},
    textures: () => { entered(); return new Promise<void>(() => {}); },
  }, 'main', {}, life.signal);
  await started;
  life.abort(new Error('replaced'));
  await expect(task).rejects.toThrow('replaced');
});
