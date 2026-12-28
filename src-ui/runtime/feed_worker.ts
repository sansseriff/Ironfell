/** The sandbox one feed runs in: a module worker of its own, with no page, network or storage. */
import { FeedRunner, type FromFeed, type ToFeed } from './feed_runner';
import { seal } from './sandbox';

const send = postMessage.bind(globalThis) as (m: FromFeed, transfer: Transferable[]) => void;
seal();
const runner = new FeedRunner();
self.onmessage = (e: MessageEvent<ToFeed>) => { const said = runner.hear(e.data); send(said, said.bytes ? [said.bytes.buffer] : []); };
