# 2026-11-06: a multi-context component, then "why so much thinking?"

From the bridge log, `.agents/agent-logs/2026-11-06.jsonl`. Transport
`claude:local:opus`. The oldest of the three sessions: several things it asks for
were built later (prompt topics on 2026-11-09, `plans/specs/prompt-topics.md`; chat
history sent with each turn: this session's turns carried `historyMessages: 0`). Items
still open from it: `AF-18`–`AF-20` in [`recommendations.md`](recommendations.md).

## What happened

| Turn | User asked | Outcome |
|---|---|---|
| `41af5d6a` | Design and build an interesting component with visuals across at least two contexts | Applied after 286 s of thinking (about 14,000 tokens) |
| `bf76ef96`, `69c7ace1` | Explain what you thought about for ~14,000 tokens: confusing harness, or deciding what to build? | Failed: "Claude did not return a successful text result" (both, ~2.4 s) |
| `a5bbce12` | (the build request again) | Failed after 298 s: "document changed while the agent was thinking" |
| `10f9172c` | Is the thinking because the harness is confusing, or the component was complex? | Prose (below), 15 s |

## The agent's answer, verbatim

> I can't say for sure because I can't see my earlier reasoning or our previous messages in this turn, only the current document and your question. The document doesn't suggest that a complex component structure was the cause: it only has two small definitions, one entity, a loose path, and a rectangle. If the thinking was spent on something specific, the harness is the more likely cause, though that's an inference from reading the prompt, not a record of what happened.
>
> **Likely sources of extra thinking in the harness**
> - **Several ways to build things:** A visual could be made from raw shapes, `make-component`, a definition with a template, or `place def=`. The prompt explains what each does, but not when to prefer one, so I have to work that out each time.
> - **Rules spread across sections:** Creating a working component means combining details from Definitions, Component Verbs, Ports and Signals, and Expressions. For example, I have to keep track of which verbs must be alone in an `<edit>`, and that definition bindings can only read their own nodes.
> - **Hidden state:** Linked instance pictures aren't shown unless I use `<look>`. Here, the `#O` and `#P` overrides target `#H`, which is only visible because the fiber definition is in the library.
> - **No undo or preview:** Because I can't test an edit before sending it, I'm more likely to check ids, syntax, and binding rules in advance.
>
> **What would likely make it faster, highest impact first**
> 1. **Add worked examples:** Include two or three complete `<edit>` blocks for common tasks, such as creating a component with a port-bound picture and placing and connecting it. This would probably help most, since I could adapt a pattern instead of assembling one from the rules.
> 2. **Add a decision guide:** A short rule could be: "Use a standard component if one fits, `make-component` for reusable shapes, and raw shapes for one-off decoration."
> 3. **Encourage trying an edit early:** Your `<edit-failed>` and `<revise>` loop is already a cheap way to recover. Saying "send your best attempt, as validation will catch errors" could replace a lot of upfront checking.
> 4. **Load reference sections only when needed:** Schematics, tables, narratives, and constraints could be left out unless the request or document uses them. This mainly reduces prompt size, and may also reduce distraction.
> 5. **Match the reasoning budget to the request:** Questions and simple property changes could use low effort, saving higher effort for building new structures.
>
> To confirm the cause, log the thinking from a few slow turns and sort it into three buckets: **syntax and rules**, **design choices**, and **checking document state**. The largest bucket will show you which fix to make first.
>
> If you paste the slow turn's request and thinking, I can pinpoint what caused the delay.
