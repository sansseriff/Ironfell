import { bind, definition, input, kernel, node, repeat } from './component.ts';

// A fixed data rectangle. Adjacent panels can read the same series and
// limits without sharing a navigation state or measuring a new layout.
const option = (name, value, datatype, group = 'Data') =>
  input(name, value, { id: '$' + name, datatype, show: 'auto', group });
const row = (name) => bind('$rows.repeat.item.' + name);
export default definition('plot_panel', [
  option('xs', '0 1 2 3 4', 'series'),
  option('ys', '0 0.6 0.2 0.9 0.4', 'series'),
  option('x_min', 0, 'number', 'Axes'),
  option('x_max', 4, 'number', 'Axes'),
  option('y_min', 0, 'number', 'Axes'),
  option('y_max', 1, 'number', 'Axes'),
  option('x_scale', 'linear', 'choice(linear|log)', 'Axes'),
  option('y_scale', 'linear', 'choice(linear|log)', 'Axes'),
  option('x_step', 0, 'number', 'Axes'),
  option('y_step', 0, 'number', 'Axes'),
  option('x_label', '', 'text', 'Axes'),
  option('y_label', '', 'text', 'Axes'),
  option('x_ticks', true, 'bool', 'Axes'),
  option('lines', '[]', 'list(record(axis: choice(x|y), at: number))', 'Marks'),
  option('reference_color', 'NaN', 'color | auto', 'Look'),
  option('color', 'NaN', 'color | auto', 'Look'),
  node('template', { id: '$T', notation: 'free', 'size.w': 320, 'size.h': 140 }, [
    kernel('$k', 'kernel:plot_panel', {
      name: 'panel',
      initial: bind('record(scene: list())'),
      input: bind(
        "record(kind: 'panel', xs: $xs, ys: $ys, x: list($x_min,$x_max), y: list($y_min,$y_max), sx: $x_scale, sy: $y_scale, dx: $x_step, dy: $y_step, xlabel: $x_label, ylabel: $y_label, labels: $x_ticks, lines: $lines, w: $T.size.w, h: $T.size.h, _ui: record(tokens: list(list('grid',@grid),list('axis',@axis),list('ink-2',@ink-2),list('muted',@muted),list('accent',kind($reference_color) == 'color' ? $reference_color : @accent),list('curve',kind($color) == 'color' ? $color : @series-1))))",
      ),
    }),
    repeat(
      '$rows',
      "get($k,'scene',list())",
      { name: 'panel layers', 'repeat.max': 2000, 'affords.style': 'select: inert' },
      [
        node('path', {
          name: 'layer',
          x: row('x'),
          y: row('y'),
          d: row('d'),
          'fill.color': row('fill'),
          'stroke.color': row('stroke'),
          'stroke.width': row('sw'),
          'stroke.dash': row('dash'),
        }),
        node('text', {
          name: 'label',
          x: row('tx'),
          y: row('ty'),
          content: row('text'),
          'font.size': row('size'),
          'font.weight': row('weight'),
          'fill.color': row('tcolor'),
        }),
      ],
    ),
  ]),
]);
