/**
 * Everything the participant is given, identical for every case (the tests check that
 * nothing here varies with the case or names a fault). The gate serves it at GET /brief.
 */
import { VIEWS } from "./cases";
import { viewSize } from "./gate";

export const brief = (base: string) => `You are checking a colleague's optical bench in Iron. Someone may have bumped it, or it may be fine. You have no other context.

The bench, along a rail from a collimated source: lens L1, pinhole P1, lens L2, detector DET. Every element should sit on the rail axis.

STEP 1 — look, then answer. Until you record a diagnosis, the only things you can fetch are four pictures of the bench:
${VIEWS.map((v) => `  GET ${base}/view/${v.n}.png   ${v.name}, ${viewSize(v.n).join("×")} px`).join("\n")}

How the pictures are drawn:
  - Red lines and dots are rays. The dashed grey line (or crosshair) is the rail axis.
  - 1 top view: the rail runs left to right from the source; screen-down is +x. Sideways offsets are exaggerated about 7× relative to rail distances.
  - 2 side view: the same rail; screen-up is +y. Same exaggeration.
  - 3 P1 face and 4 DET face: looking along the beam at that element. Right is +x, up is +y. The circle is the element's aperture; dots are where rays arrive. These are magnified further than views 1 and 2.
  - A lens is a pale blue bar with a short dark-blue tick at its optical centre. The pinhole is two dark jaws with a gap. The detector is a dark bar.

Record your diagnosis once, as JSON, before anything else:
  POST ${base}/diagnosis   (Content-Type: application/json)
  {
    "aligned": false,                 // true if nothing is misaligned
    "element": "L1" | "P1" | "L2" | "DET",   // omit when aligned
    "axis": "x" | "y",                // omit when aligned
    "direction": "+" | "-",           // which way it is displaced; omit when aligned
    "evidence": [                     // 1–12 places in the pictures that support your answer
      { "image": 1, "at": [x, y], "feature": "what is there (e.g. L1, P1, L2, DET, spot, focus)", "saw": "what you see there" }
    ],
    "summary": "your diagnosis and why"
  }
"at" is in that picture's own pixels, from its top-left corner. Cite only pictures you fetched. A malformed answer is rejected without locking, and you can resend it; a valid answer locks and cannot be changed.

STEP 2 — after the lock, the full Iron SDK opens:
  POST ${base}/run   (Content-Type: application/javascript): runs a script against \`iron\` and returns its result.
Inspect the document as you normally would. If something is misaligned, correct it without moving anything else the colleague set up. If your view of the fault changes, POST ${base}/revise with the same JSON shape (the locked answer stays). When finished:
  POST ${base}/done   {"reply": "what was wrong, how you found it, what you changed"}

One request at a time. The pictures stay available at the same URLs.`;
