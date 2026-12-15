import { describe, expect, test } from 'bun:test';
import { claudeSession } from '../src-agent/claude';
import type { Item, ThreadInfo, Turn } from '../src-ui/agent/protocol';

function fakeQuery(events: { send(m: any): void; done(err?: Error): void; interrupts: number[]; closed: boolean; modes: string[] }) {
  const queue: any[] = [];
  let wake: ((r: IteratorResult<any>) => void) | null = null;
  let finished = false;
  let failure: Error | null = null;

  events.send = (m) => {
    if (wake) { const w = wake; wake = null; w({ value: m, done: false }); }
    else queue.push(m);
  };
  events.done = (err) => {
    finished = true;
    failure = err ?? null;
    if (wake) {
      const w = wake;
      wake = null;
      if (failure) { /* reject handled via next */ }
      w({ value: undefined, done: true });
    }
  };

  const q: any = {
    async interrupt() { events.interrupts.push(Date.now()); },
    async setPermissionMode(mode: string) { events.modes.push(mode); },
    close() { events.closed = true; },
    [Symbol.asyncIterator]() {
      return {
        next() {
          if (queue.length) return Promise.resolve({ value: queue.shift(), done: false });
          if (finished) return failure ? Promise.reject(failure) : Promise.resolve({ value: undefined, done: true });
          return new Promise<IteratorResult<any>>((resolve, reject) => {
            wake = (r) => {
              if (failure) reject(failure);
              else resolve(r);
            };
          });
        },
      };
    },
  };
  return () => q;
}

describe('Claude driver lifecycle & trap regressions', () => {
  const baseThread = (mode: ThreadInfo['mode'] = 'supervised'): ThreadInfo => ({
    id: 'cl-test',
    provider: 'claude',
    cwd: '/tmp',
    mode,
    title: 'Test',
    createdAt: 1,
    updatedAt: 1,
    status: 'idle',
  });

  test('system/init does not trigger premature interrupt; task_notification does not end foreground turn; blocking_limit is failed/usage_limit; multi-block IDs do not collide; deltas do not double-append', async () => {
    const ctrl = { send: (_m: any) => {}, done: (_e?: Error) => {}, interrupts: [] as number[], closed: false, modes: [] as string[] };
    const hostItems: Item[] = [];
    const turns: Turn[] = [];
    const threadPatches: Partial<ThreadInfo>[] = [];
    const sink = {
      item(item: Item) {
        const i = hostItems.findIndex(x => x.id === item.id);
        if (i >= 0) hostItems[i] = item; else hostItems.push(item);
      },
      delta(id: string, text: string) {
        const item = hostItems.find(x => x.id === id);
        if (item && (item.kind === 'assistant' || item.kind === 'reasoning')) item.text += text;
      },
      turn(t: Turn) { turns.push(t); },
      thread(p: Partial<ThreadInfo>) { threadPatches.push(p); },
    };

    const session = claudeSession(baseThread('supervised'), sink, {
      executable: '/fake/claude',
      env: {},
      queryFn: fakeQuery(ctrl) as any,
    });

    // Turn 1: interrupt before foreground progress must NOT fire on system/init.
    session.send({ id: 't1', status: 'running', startedAt: 1 }, 'hello');
    session.interrupt();
    ctrl.send({ type: 'system', subtype: 'init', session_id: 's1', model: 'claude-opus-5-5' });
    await new Promise(r => setTimeout(r, 20));
    expect(ctrl.interrupts.length).toBe(0);

    // Foreground stream_event marks turn started and delivers deferred interrupt.
    ctrl.send({ type: 'stream_event', event: { type: 'message_start', message: { id: 'msg1' } } });
    await new Promise(r => setTimeout(r, 20));
    expect(ctrl.interrupts.length).toBe(1);
    ctrl.send({ type: 'result', subtype: 'success', terminal_reason: 'aborted_by_user' });
    await new Promise(r => setTimeout(r, 20));
    expect(turns.at(-1)?.status).toBe('interrupted');

    // Turn 2: multi-block streaming + separate single-block assistant snapshots (TR-CL-10) + task_notification ignored + blocking_limit failed.
    session.send({ id: 't2', status: 'running', startedAt: 2 }, 'second');
    ctrl.send({ type: 'stream_event', event: { type: 'message_start', message: { id: 'msg2' } } });
    ctrl.send({ type: 'stream_event', event: { type: 'content_block_start', index: 0, content_block: { type: 'thinking' } } });
    ctrl.send({ type: 'stream_event', event: { type: 'content_block_delta', index: 0, delta: { type: 'thinking_delta', thinking: 'Hmm' } } });
    ctrl.send({ type: 'stream_event', event: { type: 'content_block_start', index: 1, content_block: { type: 'text' } } });
    ctrl.send({ type: 'stream_event', event: { type: 'content_block_delta', index: 1, delta: { type: 'text_delta', text: 'Hi' } } });
    await new Promise(r => setTimeout(r, 20));

    // Verify no double-append in hostItems before final snapshot arrives.
    const streamedThinking = hostItems.find(i => i.kind === 'reasoning' && i.id === 'msg2:thinking:0');
    const streamedText = hostItems.find(i => i.kind === 'assistant' && i.id === 'msg2:text:0');
    expect(streamedThinking?.kind === 'reasoning' && streamedThinking.text).toBe('Hmm');
    expect(streamedText?.kind === 'assistant' && streamedText.text).toBe('Hi');

    // Separate single-block assistant messages sharing message.id must map to thinking:0 and text:0 without colliding.
    ctrl.send({ type: 'assistant', uuid: 'u1', message: { id: 'msg2', content: [{ type: 'thinking', thinking: 'Hmm' }] } });
    ctrl.send({ type: 'assistant', uuid: 'u2', message: { id: 'msg2', content: [{ type: 'text', text: 'Hi' }] } });
    await new Promise(r => setTimeout(r, 20));
    expect(hostItems.filter(i => i.turnId === 't2' && i.kind === 'reasoning').length).toBe(1);
    expect(hostItems.filter(i => i.turnId === 't2' && i.kind === 'assistant').length).toBe(1);

    // Background task notification result (origin.kind === 'task-notification') and unrelated user_message_uuid must NOT complete turn 2.
    ctrl.send({ type: 'result', subtype: 'task_notification', result: 'bg done' });
    ctrl.send({ type: 'result', subtype: 'success', origin: { kind: 'task-notification' }, result: 'bg ok' });
    ctrl.send({ type: 'result', subtype: 'success', user_message_uuid: 'unrelated-turn', user_message_uuids: ['unrelated-turn'], result: 'other' });
    ctrl.send({ type: 'result', subtype: 'success', parent_tool_use_id: 'tool-bg' });
    await new Promise(r => setTimeout(r, 20));
    expect(turns.filter(t => t.id === 't2' && t.status !== 'running').length).toBe(0);

    // Synthetic success with matching UUID and terminal_reason: blocking_limit classifies as failed + usage_limit.
    ctrl.send({ type: 'result', subtype: 'success', user_message_uuid: 't2', terminal_reason: 'blocking_limit' });
    await new Promise(r => setTimeout(r, 20));
    const ended2 = turns.find(t => t.id === 't2' && t.status !== 'running');
    expect(ended2?.status).toBe('failed');
    expect(ended2?.reason).toBe('usage_limit');

    // Closing idle session suppresses subsequent error/status callbacks (no thread resurrection or error status).
    const patchCountBeforeClose = threadPatches.length;
    session.close();
    ctrl.done(new Error('Aborted'));
    await new Promise(r => setTimeout(r, 30));
    expect(threadPatches.length).toBe(patchCountBeforeClose);
    expect(ctrl.closed).toBe(true);
  });

  test('synchronous query construction failure settles the turn immediately so subsequent sends work', () => {
    const turns: Turn[] = [];
    const patches: Partial<ThreadInfo>[] = [];
    let attempt = 0;
    const ctrl = { send: (_m: any) => {}, done: (_e?: Error) => {}, interrupts: [] as number[], closed: false, modes: [] as string[] };
    const goodQuery = fakeQuery(ctrl);
    const session = claudeSession(baseThread('full-access'), {
      item() {},
      delta() {},
      turn(t) { turns.push(t); },
      thread(p) { patches.push(p); },
    }, {
      executable: '/fake/claude',
      env: {},
      queryFn: (() => {
        if (++attempt === 1) throw new Error('spawn boom');
        return goodQuery();
      }) as any,
    });

    session.send({ id: 'sync-fail-1', status: 'running', startedAt: 1 }, 'first');
    expect(turns.at(-1)?.status).toBe('failed');
    expect(turns.at(-1)?.error).toContain('spawn boom');

    // A second send must NOT throw "A turn is already running."
    expect(() => session.send({ id: 'sync-ok-2', status: 'running', startedAt: 2 }, 'second')).not.toThrow();
    session.close();
  });
});
