// The worker for the Rust tests (core/iron_document/tests/kernels.rs): a line on stdin is a batch as
// `programs.rs` hands it out, a line on stdout the packet that answers it (`pack.ts`), in hexadecimal digits.
import { LiveModels } from '../src-ui/runtime/live_models';
const models = new LiveModels();
for await (const line of console) if (line) process.stdout.write(Buffer.from(models.run(JSON.parse(line))).toString("hex") + "\n");
