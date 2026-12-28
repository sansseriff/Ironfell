//! What a program imports (plans/specs/library-code.md): `import { snell } from
//! 'optics'`. A name is a program in the document's library, or a component
//! there, whose own program it is, or one of Iron's (`std:motion`). What a program
//! runs is its source with those it imports beside it, so another text of any of
//! them is another program, and nothing else needs to know. `link.ts` reads them.

use crate::facet::{FacetKind, Name, Query};
use crate::op::Op;
use crate::{LeafPath, NodeId, StoreCore, Tree};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A program's own source, and with what it imports.
#[derive(Clone, Debug, Default)]
pub(crate) struct Linked {
    raw: Arc<str>,
    pub(crate) text: Arc<str>,
    /// If it imports anything: the state of the library that this is of.
    at: Option<u64>,
}

/// The names that `source` may import: words in quotes after `from` or `import`.
/// Some may stand in a comment or a text, which costs a look and no more.
fn names(source: &str) -> impl Iterator<Item = &str> {
    ["from", "import"].into_iter().flat_map(move |word| source.match_indices(word).map(move |(i, _)| source[i + word.len()..].trim_start())).filter_map(|mut rest| {
        loop {
            rest = if let Some(comment) = rest.strip_prefix("/*") { comment.split_once("*/")?.1 } else if let Some(comment) = rest.strip_prefix("//") { comment.split_once('\n')?.1 } else { break }.trim_start();
        }
        let quote = rest.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        rest[1..].split([quote, '\n']).next().filter(|name| !name.is_empty())
    })
}

/// The source of what `name` names.
pub(crate) fn exported<'a>(doc: Tree<'a>, name: &str) -> Option<&'a str> {
    if let Some(key) = name.strip_prefix("std:") {
        return crate::standard::module(key);
    }
    let code = |n: NodeId| doc.get::<Query>(n)?.source.constant()?.as_str().filter(|s| !s.is_empty());
    let is = |n: NodeId, ty: &str| doc.is_live(n) && doc.ty_of(n).is_some_and(|t| t.name() == ty);
    let called = |n: NodeId| doc.get::<Name>(n).and_then(|x| x.text.constant()).and_then(|v| v.as_str()) == Some(name);
    let all = doc.children(crate::standard::root_of(doc, crate::standard::LIBRARY)?);
    let own = all.iter().find(|&&n| is(n, "code_model") && called(n)).and_then(|&n| code(n));
    own.or_else(|| {
        let of = *all.iter().find(|&&n| is(n, "definition") && called(n))?;
        doc.descendants(of).into_iter().filter(|&n| is(n, "code_model")).find_map(code)
    })
}

/// Whether any of `ops` made another library of code: a program or a component
/// made or gone, or another text or name of one there.
fn another_library<'a>(doc: Tree<'_>, mut ops: impl Iterator<Item = &'a Op>) -> bool {
    ops.any(|op| match op {
        Op::Create { ty, parent, .. } => ty.name() == "library" || matches!(ty.name(), "code_model" | "definition") && parent.is_some_and(|p| doc.ty_of(p).is_none_or(|t| t.name() == "library") || crate::expand::in_library(doc, p)),
        Op::Reparent { id, .. } => doc.ty_of(*id).is_some_and(|t| matches!(t.name(), "code_model" | "definition")),
        Op::Set { id, path, .. } => matches!((path.facet, path.field), (FacetKind::Query, "source") | (FacetKind::Name, "text")) && crate::expand::in_library(doc, *id),
        _ => false,
    })
}

impl StoreCore {
    /// `source` with what it imports, for a host to run by itself.
    pub fn linked(&self, source: &str) -> Arc<str> { self.with_imports(source, None).text }
    /// The same of program `n`, wherever it is.
    pub fn code_of(&self, n: NodeId) -> Option<Arc<str>> {
        let read = |field| self.resolved(n, LeafPath { facet: FacetKind::Query, field });
        if read("model")?.as_str() != Some("code:js") { return None; }
        read("source")?.as_str().map(|s| self.linked(s))
    }
    /// `raw`, the source of a program or a feed, as it is to run. `had` was that until now.
    pub(crate) fn with_imports(&self, raw: &str, had: Option<&Linked>) -> Linked {
        if let Some(had) = had.filter(|had| *had.raw == *raw && had.at.is_none_or(|at| at == self.library)) {
            return had.clone();
        }
        let own: Arc<str> = raw.into();
        if names(raw).next().is_none() {
            return Linked { raw: own.clone(), text: own, at: None };
        }
        let (doc, mut found, mut next) = (self.tree(), BTreeMap::new(), vec![raw]);
        while let Some(source) = next.pop() {
            for name in names(source) {
                if !found.contains_key(name) && let Some(code) = exported(doc, name) {
                    found.insert(name, code);
                    next.push(code);
                }
            }
        }
        let text = if found.is_empty() { own.clone() } else { format!("//@imports {}\n{raw}", serde_json::to_string(&found).expect("texts")).into() };
        Linked { raw: own, text, at: Some(self.library) }
    }

    /// After `ops`, which `inverse` undoes: who imports is looked at again if the library's code may be another.
    pub(crate) fn library_changed(&mut self, ops: &[&Op], inverse: &[Op]) {
        if another_library(self.tree(), ops.iter().copied().chain(inverse)) {
            self.library += 1;
            let who = self.importers();
            self.touch_queries(who);
        }
    }
    pub(crate) fn importers(&self) -> Vec<NodeId> {
        self.programs.sources().chain(self.queries.sources()).filter(|(_, s)| s.at.is_some()).map(|(n, _)| n).collect()
    }
    /// Those that `ops` may have made another program of, by what they import.
    pub(crate) fn importers_of<'a>(&self, ops: impl Iterator<Item = &'a Op>) -> Vec<NodeId> {
        if !another_library(self.tree(), ops) { return vec![]; }
        self.programs.sources().chain(self.queries.sources()).filter(|(_, s)| s.at.is_some() && self.with_imports(&s.raw, Some(s)).text != s.text).map(|(n, _)| n).collect()
    }
}

#[test]
fn the_names_that_a_source_imports() {
    let source = "import { a, b as c } from 'one';\nimport \"two\"\nexport * from\n  'three';\n// far from it: 'no'\nimport four from 'std:four'";
    let mut all: Vec<_> = names(source).collect();
    all.sort();
    assert_eq!(all, ["one", "std:four", "three", "two"]);
}

#[test]
fn the_names_a_source_may_import() {
    let of = |s| names(s).collect::<Vec<_>>();
    assert_eq!(of("import { a } from 'x'; import\n  \"y\"; export * from /* a */ // b\n 'std:z';"), ["x", "std:z", "y"]);
    assert!(of("the import of tea from China; import /* never closed").is_empty());
}
