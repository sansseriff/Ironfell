import { validImages, wireImages, type ModelImage } from './images';
import { marked } from 'marked';

export interface ConversationMessage {
  role: 'user' | 'assistant';
  content: string;
  images?: ModelImage[];
}

export interface ConversationOptions {
  history?: ConversationMessage[];
  images?: ModelImage[];
  allowTextReply?: boolean;
  /** The chat turn's id: sent with each model call and the outcome, for the agent log. */
  turnId?: string;
}

export function executableReply(text: string): string {
  return marked.lexer(text).map(token => {
    if (token.type === 'html') return token.raw;
    if ((token.type === 'paragraph' || token.type === 'text') && 'tokens' in token && token.tokens) {
      return token.tokens.filter(part => part.type === 'html' || part.type === 'text').map(part => part.raw).join('');
    }
    return '';
  }).join('\n');
}

/** One history message's share; the whole history's. */
const MESSAGE_LIMIT = 8000;
const HISTORY_LIMIT = 48000;
/** An edit longer than this is replaced in a long message by a marker. */
const EDIT_KEEP = 1500;

/** A long `<edit>`/`<revise>` block as a one-line marker saying what it held
 *  (`<edit elided="2 rect, 4 set" chars="5210"/>`), so history never carries
 *  half an edit for the model to imitate (AF-9). */
function elideEdit(block: string): string {
  const verb = /^<(\w+)/.exec(block)?.[1] ?? 'edit';
  const counts = new Map<string, number>();
  // Its direct ops: every opening tag but the block's own.
  for (const m of block.slice(1).matchAll(/<([a-z][\w-]*)/g)) counts.set(m[1], (counts.get(m[1]) ?? 0) + 1);
  const held = [...counts].map(([tag, n]) => `${n} ${tag}`).join(', ');
  return `<${verb} elided="${held}" chars="${block.length}"/>`;
}

/** A message cut to `limit` characters without breaking an edit or a line:
 *  long edits become markers first; then, if still too long, it ends at a
 *  paragraph (or line) boundary with a note of what was left out. */
export function fitMessage(content: string, limit: number): string {
  if (content.length <= limit) return content;
  content = content.replace(/<(edit|revise)\b[\s\S]*?<\/\1>/g, block => block.length > EDIT_KEEP ? elideEdit(block) : block);
  if (content.length <= limit) return content;
  content = content.replace(/<(edit|revise)\b[\s\S]*?<\/\1>/g, elideEdit);
  if (content.length <= limit) return content;
  const room = Math.max(0, limit - 48);
  const head = content.slice(0, room);
  const cut = Math.max(head.lastIndexOf('\n\n'), head.lastIndexOf('\n'));
  const kept = cut > room / 2 ? head.slice(0, cut) : head.slice(0, Math.max(0, head.lastIndexOf(' ')));
  // A marker never splits: a cut inside one drops the partial tag.
  const safe = kept.replace(/<[^>]*$/, '');
  return `${safe}\n[… ${content.length - safe.length} characters omitted]`;
}

export function boundedHistory(messages: ConversationMessage[] = []): ConversationMessage[] {
  let remaining = HISTORY_LIMIT;
  let imageBudget = 4_000_000;
  const result: ConversationMessage[] = [];
  for (const message of messages.slice(-12).reverse()) {
    if (!message || !['user', 'assistant'].includes(message.role) || typeof message.content !== 'string') continue;
    if (remaining < 200) break;
    const content = fitMessage(message.content, Math.min(MESSAGE_LIMIT, remaining));
    if (!content) break;
    // Newest first, each image on its own: the most recent references are the
    // ones kept, and the model is told when any were left out.
    const attached = message.role === 'user' && validImages(message.images) ? message.images : [];
    const images = wireImages(attached).filter(image => {
      if (image.data.length > imageBudget) return false;
      imageBudget -= image.data.length;
      return true;
    });
    const omitted = attached.length - images.length;
    const note = omitted ? `\n[${omitted} image${omitted === 1 ? '' : 's'} attached here ${omitted === 1 ? 'is' : 'are'} not resent]` : '';
    result.unshift({ role: message.role, content: content + note, ...(images.length ? { images } : {}) });
    remaining -= content.length;
  }
  return result;
}
