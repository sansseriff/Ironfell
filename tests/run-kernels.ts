// The worker for the Rust tests (core/iron_document/tests/kernels.rs): a line on stdin is a batch as
// `tell.rs` writes it, a line on stdout the packet that answers it (`pack.ts`), both in hexadecimal digits.
import { LiveModels } from '../src-ui/runtime/live_models';
const models = new LiveModels();
for await (const line of console) if (line) process.stdout.write(Buffer.from(models.run(models.read(new Uint8Array(Buffer.from(line, 'hex'))))).toString("hex") + "\n");
