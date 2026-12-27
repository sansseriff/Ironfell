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
/** What a code model's shapes are drawn by, in the group that repeats its `scene`: a node of each kind
 *  (`drawn.json`), holding what a program that does not say gets. SVG's defaults: filled black, no stroke. */
export const drawn = (dims: '2d' | '3d'): Part[] => {
  const paint = {'fill.color': '#000000', 'stroke.color': '#00000000', 'stroke.width': 1, 'stroke.dash': '', 'appearance.opacity': 1};
  return dims === '3d'
    ? [node("mesh", {name:"solid", asset:"cube", 'fill.color':'#b0b0b0'}), node("line3", {name:"line", 'fill.color':'#495057'})]
    : [
      node("rect", {name:"rect", x:0, y:0, w:0, h:0, 'corners.tl':0, 'corners.tr':0, 'corners.br':0, 'corners.bl':0, ...paint}),
      node("ellipse", {name:"ellipse", x:0, y:0, rx:0, ry:0, ...paint}),
      node("path", {name:"path", x:0, y:0, ...paint}),
      node("text", {name:"text", x:0, y:0, content:'', 'font.size':14, 'font.weight':400, 'fill.color':'#111111', 'appearance.opacity':1}),
      node("raster", {name:"raster", x:0, y:0, w:1, h:1, 'appearance.opacity':1}),
    ];
};
export const kernel = (id: string, source: string, props: Props) =>
  node("code_model", {id, model:"code:js", source, debounce:0, ...props});
