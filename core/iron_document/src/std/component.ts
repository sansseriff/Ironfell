// Standard components and SDK builds emit the same create-intent children.
// Formulas remain document bindings. None of these functions runs per frame.
type Props = Record<string, unknown>;
type Part = Record<string, unknown>;

export const bind = (formula: string) => ({bind: formula});
export function node(type: string, {id, ...props}: Props, children?: Part[]): Part {
  return {type, ...(id ? {id} : {}), props, ...(children ? {children} : {})};
}
export const definition = (name: string, children: Part[]) => node("definition", {name}, children);
export const input = (name: string, signal: unknown, options: Props = {}) =>
  node("port_spec", {name, kind:"value", dir:"in", signal, ...options});
export const output = (name: string, signal: unknown, options: Props = {}) =>
  node("port_spec", {name, kind:"value", dir:"out", signal, ...options});
export const repeat = (id: string, each: string, props: Props, children: Part[]) =>
  node("group", {...props, id, "repeat.each":bind(each)}, children);
export const kernel = (id: string, source: string, props: Props) =>
  node("code_model", {id, model:"code:js", source, debounce:0, ...props});
