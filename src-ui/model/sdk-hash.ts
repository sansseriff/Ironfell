export function sdkSourceHash(text: string): string {
  let a = 0x811c9dc5, b = 0x84222325;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    a = Math.imul(a ^ c, 0x01000193) >>> 0;
    b = Math.imul(b ^ ((c >>> 8) | ((c & 0xff) << 8)) ^ i, 0x85ebca6b) >>> 0;
  }
  a = Math.imul(a ^ (a >>> 16), 0x85ebca6b) >>> 0;
  b = Math.imul(b ^ (b >>> 16), 0xc2b2ae35) >>> 0;
  return `${text.length}:${a.toString(16).padStart(8, '0')}${b.toString(16).padStart(8, '0')}`;
}
