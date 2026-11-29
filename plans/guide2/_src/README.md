# Guide sources

The published guide is [Iron Engine Guide](../index.html). The refresh
covers the engine through `6a2f005`, including node inspection, owner demand, shared template diffs and scoped host reads. See the [refresh log](../refresh-log.md)
for chapter status and validation.

Edit the authored pages in `src/`, the navigation metadata in `build.py` when
adding a chapter, and the field-guide table in `entries.py`. Rebuild from the
repository root.

```sh
python3 plans/guide2/_src/build.py
python3 plans/guide2/_src/check.py
```

The generator validates named references, code excerpt boundaries and field-guide
symbols before writing the generated pages in the parent folder. If an excerpt
drifts, read the current function and verify the surrounding explanation before
moving its line range. The structural checker covers local links and fragments,
duplicate ids, the main heading and leftover source tags.

The pages can be opened on disk. Syntax highlighting is bundled and fonts fall
back to system fonts. Editor links identify the checkout where the guide was built.
