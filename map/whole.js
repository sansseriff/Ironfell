// The subsystems of Iron, one inside another. `file`: where it is described; those without are still to be.
export const systems = [
  { id: 'iron', name: 'Iron', what: 'A document that draws itself, and changes while one looks.' },

  { id: 'document', in: 'iron', name: 'Document', what: 'What is written down: nodes with facets, changed by transactions, undone, saved.', code: 'core/iron_document/src/document.rs#Document' },
  { id: 'graph', in: 'iron', name: 'Graph', what: 'What follows from what is written down. Each value knows who reads it, by number.', code: 'core/iron_document/src/graph.rs#Reactive' },
  { id: 'edge', in: 'iron', name: 'The edge between Rust and JavaScript', what: 'How the graph has programs worked out on another thread, and never shows a mix of old and new.', code: 'core/iron_document/src/programs.rs#Programs', file: 'edge.js' },
  { id: 'program', in: 'iron', name: 'Inside a program', what: 'A graph of its own in JavaScript: signals, state, shapes, one watcher for each property.', code: 'src-ui/model/live.ts#wired' },
  { id: 'feeds', in: 'iron', name: 'Feeds', what: 'Simulations that never wait and hand over whole frames.', code: 'src-ui/runtime/feed_runner.ts#FeedRunner' },
  { id: 'layout', in: 'iron', name: 'Layout', what: 'Rows, columns and grids: where things stand that do not say it themselves.', code: 'core/iron_document/src/layout.rs#lay_out' },
  { id: 'text', in: 'iron', name: 'Text', what: 'Fonts, lines, and how large words are.', code: 'core/iron_text/src/lib.rs#TextLayout' },
  { id: 'picture', in: 'iron', name: '2D picture', what: 'The page as a list of drawing orders, of which only the changed ones are made again.', code: 'engine/panels.rs#Page' },
  { id: 'scene', in: 'iron', name: '3D scene', what: 'Meshes, materials, light and camera.', code: 'engine/render3d/forward.rs#Forward' },
  { id: 'gpu', in: 'iron', name: 'Panels and passes', what: 'What stays on the graphics card from frame to frame, what is written over, and which panels are drawn again.', code: 'engine/panels.rs#Panels' },
  { id: 'host', in: 'iron', name: 'Frames and hosts', what: 'Who starts a frame, on the web and in the app for macOS, and when none is drawn.', code: 'engine/editor.rs#Editor.tick' },
  { id: 'gestures', in: 'iron', name: 'Hands', what: 'From a pointer to a preview, and from its end to one transaction.', code: 'engine/editor.rs#Gesture' },
  { id: 'agent', in: 'iron', name: 'Agents', what: 'The scripts that read, edit and check a document.', code: 'src-ui/model/code-tools.ts#makeCodeTools' },
  { id: 'saving', in: 'iron', name: 'Saving and rooms', what: 'Snapshot and log on disk, and others who edit at the same time.', code: 'core/iron_document/src/serial.rs#SCHEMA' },
];
