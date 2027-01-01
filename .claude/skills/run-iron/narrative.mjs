/** A new narrative in the document of `page`, as an agent writes one: what it speaks of can be named by id. (`narrative_create` takes a text from elsewhere.) */
export const createNarrative = (page, name, markdown) =>
  page.evaluate(async (args) => {
    const r = await __iron.code.run(`const [name, markdown] = ${JSON.stringify(args)}, tx = await iron.tx(), n = tx.createNarrative(name, markdown), done = await tx.commit(name); return { ok: done.ok, id: n.id, error: done.errors?.join("; ") };`);
    return r.ok ? r.returned : r;
  }, [name, markdown]);
