//! Declared types at a component's boundary (plans/specs/types-and-units.md):
//! what an input or output port carries, written in `port.datatype` as a small
//! grammar (`nm`, `length`, `choice(hidden|shown)`, `like(xs) | auto`, …).
//!
//! Strict at the boundary, loose inside: formulas stay dynamically typed;
//! a declared type checks a value set on an argument, a value arriving at a
//! port, and a connection between two declared ports. An undeclared port is
//! *loose* and never an obstacle (§3.5, gradual typing): the empty text.

use crate::Tree;
use crate::units::{self, Dim};
use crate::value::Value;
use std::fmt;

/// What a port carries.
#[derive(Clone, Debug, PartialEq)]
pub enum Base {
    /// Anything (also what an undeclared port is).
    Any,
    /// A plain number.
    Number,
    /// A quantity of one dimension, shown in `unit` when given.
    Quantity { dim: Dim, unit: Option<String> },
    /// A quantity of the dimension another input's value has (`like(xs)`:
    /// a plot's range is in its data's unit, whatever that is).
    Like(String),
    /// A series, of one dimension when given.
    Series(Option<Dim>),
    /// One of these words.
    Choice(Vec<String>),
    Bool,
    Color,
    Text,
    /// A function of this many arguments.
    Fn(usize),
    /// A node of the document (a reference: a button's target).
    Node,
    /// An ordered run of values of one type (`list(record(…))`). One value
    /// is taken as a list of one.
    List(Box<Type>),
    /// Named fields, each typed, with a default when it may be left out.
    Record(Vec<Field>),
}

/// A record type's field: `color: color | auto = auto`.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Type,
    /// What a value that leaves the field out takes; `None`: required.
    pub default: Option<Value>,
}

/// `text` split at `sep` outside parentheses and quotes.
fn split_top(text: &str, sep: char) -> Vec<&str> {
    let (mut depth, mut quote, mut start, mut out) = (0i32, None::<char>, 0usize, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '\'' | '"' if quote.is_none() => quote = Some(c),
            c if Some(c) == quote => quote = None,
            '(' if quote.is_none() => depth += 1,
            ')' if quote.is_none() => depth -= 1,
            c if c == sep && depth == 0 && quote.is_none() => {
                out.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

/// A field's default as written: `auto`, a number, a quoted or bare word,
/// or a colour, taken as the field's type takes it.
fn parse_default(text: &str, ty: &Type) -> Result<Value, String> {
    ty.check(&literal(text), &|_| None).map_err(|e| format!("default {}: {e}", text.trim()))
}

/// A literal as written in a type: `auto`, a number, a quoted or bare word,
/// a colour, `[]`.
fn literal(text: &str) -> Value {
    let t = text.trim();
    if t == "auto" {
        Value::Number(f64::NAN)
    } else if let Ok(x) = t.parse::<f64>() {
        Value::Number(x)
    } else if let Some(q) = t.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')).or_else(|| t.strip_prefix('"').and_then(|r| r.strip_suffix('"'))) {
        Value::Str(q.to_owned())
    } else if t == "true" || t == "false" {
        Value::Bool(t == "true")
    } else if let Some(c) = crate::compose::hex_color(t) {
        c
    } else if t == "[]" {
        Value::list(Vec::new())
    } else {
        Value::Str(t.to_owned())
    }
}

/// A declared type: a base, and whether `auto` (stored as NaN) is allowed.
#[derive(Clone, Debug, PartialEq)]
pub struct Type {
    pub base: Base,
    pub auto: bool,
}

/// Named dimensions (the coherent units' quantities).
const DIMS: &[(&str, &str)] = &[
    ("length", "m"),
    ("mass", "kg"),
    ("time", "s"),
    ("current", "A"),
    ("temperature", "K"),
    ("amount", "mol"),
    ("luminosity", "cd"),
    ("frequency", "Hz"),
    ("force", "N"),
    ("pressure", "Pa"),
    ("energy", "J"),
    ("power", "W"),
    ("charge", "C"),
    ("voltage", "V"),
    ("capacitance", "F"),
    ("resistance", "Ω"),
    ("area", "m2"),
    ("volume", "m3"),
    ("speed", "m/s"),
];

fn dim_name(dim: Dim) -> String {
    DIMS.iter()
        .find(|(_, u)| units::parse_unit(u).is_ok_and(|x| x.dim == dim))
        .map(|(n, _)| (*n).to_owned())
        .unwrap_or_else(|| format!("quantity in {}", dim.canonical_unit()))
}

/// A dimension by name (`length`) or by any unit of it (`nm`).
fn parse_dim(text: &str) -> Option<(Dim, Option<String>)> {
    let t = text.trim();
    if let Some((_, u)) = DIMS.iter().find(|(n, _)| *n == t) {
        return Some((units::parse_unit(u).ok()?.dim, None));
    }
    let u = units::parse_unit(t).ok()?;
    (!u.dim.is_none()).then(|| (u.dim, Some(t.to_owned())))
}

impl Type {
    pub const ANY: Type = Type { base: Base::Any, auto: false };

    /// Parse `datatype` text; empty is loose (`any`).
    pub fn parse(text: &str) -> Result<Type, String> {
        let t = text.trim();
        if t.is_empty() {
            return Ok(Type::ANY);
        }
        // `… | auto`: the last `|` outside parentheses.
        let mut depth = 0i32;
        let mut bar = None;
        for (i, c) in t.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                '|' if depth == 0 => bar = Some(i),
                _ => {}
            }
        }
        let (body, auto) = match bar {
            Some(i) if t[i + 1..].trim() == "auto" => (t[..i].trim(), true),
            Some(_) => return Err(format!("{t:?}: only `| auto` may follow a type")),
            None => (t, false),
        };
        let inner = |name: &str| body.strip_prefix(name).and_then(|r| r.trim().strip_prefix('(')).and_then(|r| r.strip_suffix(')')).map(str::trim);
        let base = match body {
            _ if inner("list").is_some() => Base::List(Box::new(Type::parse(inner("list").expect("checked"))?)),
            _ if inner("record").is_some() => {
                let mut fields: Vec<Field> = Vec::new();
                for part in split_top(inner("record").expect("checked"), ',').into_iter().map(str::trim).filter(|p| !p.is_empty()) {
                    let (name, rest) = part.split_once(':').ok_or_else(|| format!("record field {part:?}: write name: type (= default)"))?;
                    let name = name.trim();
                    if name.is_empty() || !name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                        return Err(format!("record field {name:?}: a name is letters, digits and _"));
                    }
                    if fields.iter().any(|f| f.name == name) {
                        return Err(format!("record field {name} is given twice"));
                    }
                    let (ty, default) = match split_top(rest, '=').as_slice() {
                        [ty] => (Type::parse(ty)?, None),
                        [ty, d] => {
                            let ty = Type::parse(ty)?;
                            let d = parse_default(d, &ty).map_err(|e| format!("record field {name}: {e}"))?;
                            (ty, Some(d))
                        }
                        _ => return Err(format!("record field {name}: one = default at most")),
                    };
                    fields.push(Field { name: name.to_owned(), ty, default });
                }
                if fields.is_empty() {
                    return Err("record() needs at least one field: record(x: number)".into());
                }
                Base::Record(fields)
            }
            "any" => Base::Any,
            "number" => Base::Number,
            "bool" => Base::Bool,
            "color" | "colour" => Base::Color,
            "text" => Base::Text,
            "node" => Base::Node,
            "series" => Base::Series(None),
            _ if inner("series").is_some() => {
                let d = inner("series").expect("checked");
                if d == "any" || d.is_empty() { Base::Series(None) } else { Base::Series(Some(parse_dim(d).ok_or_else(|| format!("series({d}): not a dimension or unit"))?.0)) }
            }
            _ if inner("choice").is_some() => {
                let opts: Vec<String> = inner("choice").expect("checked").split('|').map(|o| o.trim().to_owned()).filter(|o| !o.is_empty()).collect();
                if opts.is_empty() {
                    return Err("choice() needs at least one option: choice(a|b)".into());
                }
                Base::Choice(opts)
            }
            _ if inner("fn").is_some() => Base::Fn(inner("fn").expect("checked").parse().map_err(|_| format!("{body}: fn(n) takes a count of arguments"))?),
            _ if inner("like").is_some() => Base::Like(inner("like").expect("checked").to_owned()),
            _ => {
                // `length in nm`, `length`, or a unit (`nm`).
                let (d, u) = match body.split_once(" in ") {
                    Some((d, u)) => {
                        let (dim, _) = parse_dim(d).ok_or_else(|| format!("{d:?} is not a dimension"))?;
                        let unit = units::parse_unit(u).map_err(|e| e.to_string())?;
                        if unit.dim != dim {
                            return Err(format!("{u} is not a unit of {d}"));
                        }
                        (dim, Some(u.trim().to_owned()))
                    }
                    None => parse_dim(body).ok_or_else(|| format!("{body:?} is not a type: number, a unit or dimension (nm, length), series, choice(a|b), bool, color, text, fn(n), like(input), any; add | auto"))?,
                };
                Base::Quantity { dim: d, unit: u }
            }
        };
        Ok(Type { base, auto })
    }

    pub fn is_loose(&self) -> bool {
        self.base == Base::Any && !self.auto
    }

    /// The options of a choice.
    pub fn options(&self) -> Option<&[String]> {
        match &self.base {
            Base::Choice(o) => Some(o),
            _ => None,
        }
    }

    /// The unit a quantity is shown and typed in.
    pub fn display_unit(&self) -> Option<&str> {
        match &self.base {
            Base::Quantity { unit: Some(u), .. } => Some(u),
            _ => None,
        }
    }

    /// `v` as this type takes it, or why not. `like` reads the named
    /// input's value through `other`.
    pub fn check(&self, v: &Value, other: &dyn Fn(&str) -> Option<Value>) -> Result<Value, String> {
        if self.auto && matches!(v, Value::Number(x) if x.is_nan()) {
            return Ok(v.clone());
        }
        if self.auto && v.as_str() == Some("auto") {
            return Ok(Value::Number(f64::NAN));
        }
        let want = || format!("expects {self}, got {}", describe(v));
        match &self.base {
            Base::Any => Ok(v.clone()),
            Base::Number => match v {
                Value::Number(_) => Ok(v.clone()),
                Value::Quantity { dim, .. } if dim.is_none() => Ok(v.clone()),
                _ => Err(want()),
            },
            Base::Quantity { dim, unit } => match v.as_quantity() {
                Some((_, d)) if d == *dim => Ok(v.clone()),
                // A bare number is in the display unit (`1550` into `nm`).
                Some((x, d)) if d.is_none() && matches!(v, Value::Number(_)) => match unit {
                    Some(u) => Ok(Value::quantity(x * units::parse_unit(u).map_err(|e| e.to_string())?.factor, *dim)),
                    None => Err(format!("{}: write it with a unit (3 mm)", want())),
                },
                _ => Err(want()),
            },
            Base::Like(name) => {
                let Some(model) = other(name) else { return Ok(v.clone()) };
                let dim = model.as_series().map(|(_, d)| d).or_else(|| model.as_quantity().map(|(_, d)| d));
                let got = v.as_quantity().map(|(_, d)| d);
                match (dim, got) {
                    // Plain data has no unit to match (a function plot's
                    // range sets its own, beside the default sample).
                    (Some(d), _) if d.is_none() => Ok(v.clone()),
                    (Some(d), Some(g)) if d == g => Ok(v.clone()),
                    (Some(d), Some(_)) => Err(format!("expects a value in {name}'s unit ({}), got {}", if d.is_none() { "a plain number".into() } else { d.canonical_unit() }, describe(v))),
                    (None, _) => Ok(v.clone()),
                    _ => Err(want()),
                }
            }
            Base::Series(dim) => match v.as_series() {
                Some((_, d)) if dim.is_none_or(|w| w == d) => Ok(v.clone()),
                // It asks for a list, and what reads it works on all of it.
                _ if matches!(v, Value::Array(_)) && dim.is_none_or(Dim::is_none) => Ok(crate::array::listed(v.clone())),
                // An empty list (a script's `[]`) is an empty series.
                _ if matches!(v, Value::List(l) if l.is_empty()) => Ok(Value::series(Vec::new(), dim.unwrap_or(Dim::NONE))),
                _ => Err(want()),
            },
            Base::Choice(opts) => match v.as_str() {
                Some(s) if opts.iter().any(|o| o == s) => Ok(Value::Enum(s.to_owned())),
                Some(s) => Err(format!("is one of {}, not {s:?}", opts.join(", "))),
                None => Err(want()),
            },
            Base::Bool => match v {
                Value::Bool(_) => Ok(v.clone()),
                _ => match v.as_str() {
                    Some("true") => Ok(Value::Bool(true)),
                    Some("false") => Ok(Value::Bool(false)),
                    _ => Err(want()),
                },
            },
            Base::Color => match v {
                Value::Color(_) => Ok(v.clone()),
                // `'#868e96'` as text, as a script writes it.
                Value::Str(s) => crate::compose::hex_color(s.trim()).ok_or_else(want),
                _ => Err(want()),
            },
            Base::Text => match v {
                Value::Str(_) => Ok(v.clone()),
                Value::Enum(s) => Ok(Value::Str(s.clone())),
                _ => Err(want()),
            },
            Base::Fn(n) => match v {
                Value::Fn(c) if c.arity() == *n => Ok(v.clone()),
                Value::Fn(c) => Err(format!("expects a function of {n}, got one of {}", c.arity())),
                _ => Err(want()),
            },
            Base::Node => match v {
                Value::Ref(_) => Ok(v.clone()),
                // An id as text (`"#12"`), as an edit writes it.
                Value::Str(s) => s.trim().parse().map(Value::Ref).map_err(|_| want()),
                _ => Err(want()),
            },
            Base::List(item) => {
                let items = match v {
                    Value::List(_) | Value::Series { .. } | Value::Array(_) => v.elements().expect("a list"),
                    // One value is a list of one.
                    v => vec![v.clone()],
                };
                let checked = items.iter().enumerate().map(|(i, x)| item.check(x, other).map_err(|e| format!("item {i}: {e}"))).collect::<Result<Vec<_>, _>>()?;
                Ok(Value::list(checked))
            }
            Base::Record(fields) => {
                let Value::Record { shape, .. } = v else { return Err(want()) };
                if let Some(extra) = shape.keys().iter().find(|k| !fields.iter().any(|f| f.name == **k)) {
                    return Err(format!("has no field {extra}; fields: {}", fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>().join(", ")));
                }
                let mut out = Vec::with_capacity(fields.len());
                for f in fields {
                    let x = match (v.field(&f.name), &f.default) {
                        (Some(x), _) => f.ty.check(x, other).map_err(|e| format!("{}: {e}", f.name))?,
                        (None, Some(d)) => d.clone(),
                        (None, None) => return Err(format!("needs field {} ({})", f.name, f.ty)),
                    };
                    out.push((f.name.clone(), x));
                }
                Ok(Value::record("record", out))
            }
        }
    }

    /// The type as TypeScript, for generated component APIs (`BL-1`):
    /// `list(record(…))` is an array of an interface whose defaulted fields
    /// are optional.
    pub fn typescript(&self) -> String {
        let base = match &self.base {
            Base::Any | Base::Like(_) => "any".to_owned(),
            Base::Number | Base::Quantity { .. } => "number".to_owned(),
            Base::Series(_) => "number[]".to_owned(),
            Base::Choice(o) => o.iter().map(|x| format!("'{x}'")).collect::<Vec<_>>().join(" | "),
            Base::Bool => "boolean".to_owned(),
            Base::Color | Base::Text => "string".to_owned(),
            Base::Fn(n) => format!("({}) => number", (0..*n).map(|i| format!("x{i}: number")).collect::<Vec<_>>().join(", ")),
            Base::Node => "NodeRef".to_owned(),
            Base::List(item) => match &item.base {
                Base::Choice(_) => format!("({})[]", item.typescript()),
                _ if item.auto => format!("({})[]", item.typescript()),
                _ => format!("{}[]", item.typescript()),
            },
            Base::Record(fields) => format!("{{ {} }}", fields.iter().map(|f| format!("{}{}: {}", f.name, if f.default.is_some() { "?" } else { "" }, f.ty.typescript())).collect::<Vec<_>>().join("; ")),
        };
        if self.auto { format!("{base} | 'auto'") } else { base }
    }

    /// Whether an out port of type `self` may feed an in port of type
    /// `into` (§3.5): loose either side always may; two declared types must
    /// agree. `Err` says why not.
    pub fn feeds(&self, into: &Type) -> Result<(), String> {
        use Base::*;
        let ok = match (&self.base, &into.base) {
            (Any, _) | (_, Any) | (Like(_), _) | (_, Like(_)) => true,
            (Quantity { dim: a, .. }, Quantity { dim: b, .. }) => a == b,
            (Number, Quantity { dim, .. }) | (Quantity { dim, .. }, Number) => dim.is_none(),
            (Series(a), Series(b)) => a.is_none() || b.is_none() || a == b,
            (Choice(a), Choice(b)) => a.iter().all(|o| b.contains(o)),
            (Choice(_), Text) => true,
            (Fn(a), Fn(b)) => a == b,
            (List(a), List(b)) => a.feeds(b).is_ok(),
            // Every field the input needs, of a type that fits.
            (Record(a), Record(b)) => b.iter().all(|f| match a.iter().find(|g| g.name == f.name) {
                Some(g) => g.ty.feeds(&f.ty).is_ok(),
                None => f.default.is_some(),
            }),
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        };
        if ok { Ok(()) } else { Err(format!("{into} cannot take {self}")) }
    }

    /// The type a value suggests (the inspector's "infer from the value").
    pub fn of_value(v: &Value) -> Type {
        let base = match v {
            Value::Number(x) if x.is_nan() => return Type { base: Base::Number, auto: true },
            Value::Number(_) => Base::Number,
            Value::Quantity { dim, .. } => Base::Quantity { dim: *dim, unit: Some(units::display_unit(v.as_quantity().map_or(0.0, |q| q.0), *dim).0) },
            Value::Series { dim, .. } => Base::Series(Some(*dim)),
            Value::Array(_) => Base::Series(Some(Dim::NONE)),
            Value::Enum(s) => Base::Choice(vec![s.clone()]),
            Value::Str(_) => Base::Text,
            Value::Bool(_) => Base::Bool,
            Value::Color(_) => Base::Color,
            Value::Fn(c) => Base::Fn(c.arity()),
            Value::List(_) => Base::List(Box::new(Type::ANY)),
            _ => Base::Any,
        };
        Type { base, auto: false }
    }
}

/// An edit to a `list(record(…))` value, as the inspector's repeatable
/// group makes it (bitter-lesson `BL-2`).
#[derive(Clone, Debug, serde::Deserialize)]
#[serde(tag = "verb", rename_all = "snake_case")]
pub enum ListEdit {
    /// Append a record of the fields' defaults (required ones empty or 0).
    Add,
    Remove { index: usize },
    /// Move item `index` to `to`.
    Move { index: usize, to: usize },
    /// Set one field of one item from text, as the field's type reads it.
    Set { index: usize, field: String, text: String },
}

impl Type {
    /// The fields of a `list(record(…))`, for the inspector's rows.
    pub fn list_fields(&self) -> Option<&[Field]> {
        match &self.base {
            Base::List(item) => match &item.base {
                Base::Record(fields) => Some(fields),
                _ => None,
            },
            _ => None,
        }
    }

    /// `current` (a `list(record(…))` constant) with `edit` made, checked.
    pub fn edit_list(&self, current: &Value, edit: &ListEdit) -> Result<Value, String> {
        let fields = self.list_fields().ok_or_else(|| format!("{self} is not a list of records"))?;
        let none = |_: &str| None;
        let mut items = self.check(current, &none)?.elements().unwrap_or_default();
        let at = |i: usize, n: usize| if i < n { Ok(i) } else { Err(format!("no item {i}; the list has {n}")) };
        match edit {
            ListEdit::Add => {
                let blank = |t: &Type| match &t.base {
                    Base::Series(_) => Value::series(Vec::new(), Dim::NONE),
                    Base::Text => Value::Str(String::new()),
                    Base::Choice(o) => Value::Enum(o[0].clone()),
                    Base::Bool => Value::Bool(false),
                    Base::List(_) => Value::list(Vec::new()),
                    _ => Value::Number(0.0),
                };
                items.push(Value::record("record", fields.iter().map(|f| (f.name.clone(), f.default.clone().unwrap_or_else(|| blank(&f.ty))))));
            }
            ListEdit::Remove { index } => {
                items.remove(at(*index, items.len())?);
            }
            ListEdit::Move { index, to } => {
                let item = items.remove(at(*index, items.len())?);
                items.insert((*to).min(items.len()), item);
            }
            ListEdit::Set { index, field, text } => {
                let i = at(*index, items.len())?;
                let f = fields.iter().find(|f| f.name == *field).ok_or_else(|| format!("no field {field}"))?;
                let t = text.trim();
                let v = if t.is_empty() {
                    f.default.clone().ok_or_else(|| format!("{field} is required"))?
                } else if let Some(Ok(series)) = Value::parse_series(t) {
                    series
                } else {
                    match crate::expr::Expr::parse(t).ok().and_then(|e| e.eval(&|_| None).ok()) {
                        Some(v) => v,
                        None => literal(t),
                    }
                };
                let v = f.ty.check(&v, &none).map_err(|e| format!("{field}: {e}"))?;
                let fields_now: Vec<(String, Value)> = fields.iter().map(|g| (g.name.clone(), if g.name == *field { v.clone() } else { items[i].field(&g.name).cloned().unwrap_or(Value::Number(0.0)) })).collect();
                items[i] = Value::record("record", fields_now);
            }
        }
        self.check(&Value::list(items), &none)
    }
}

/// A field's default as the grammar writes it.
fn default_text(v: &Value) -> String {
    match v {
        Value::Number(x) if x.is_nan() => "auto".into(),
        Value::Str(s) => format!("'{s}'"),
        Value::List(l) if l.is_empty() => "[]".into(),
        v => v.to_string(),
    }
}

fn describe(v: &Value) -> String {
    match v {
        Value::Quantity { dim, .. } => format!("{} ({})", dim_name(*dim), v),
        Value::Series { dim, .. } if !dim.is_none() => format!("a series of {}", dim_name(*dim)),
        Value::Enum(s) | Value::Str(s) => format!("{s:?}"),
        v => format!("{} {v}", v.kind().name()),
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.base {
            Base::Any => f.write_str("any")?,
            Base::Number => f.write_str("number")?,
            Base::Quantity { dim, unit: Some(u) } => write!(f, "{} in {u}", dim_name(*dim))?,
            Base::Quantity { dim, unit: None } => f.write_str(&dim_name(*dim))?,
            Base::Like(n) => write!(f, "like({n})")?,
            Base::Series(None) => f.write_str("series")?,
            Base::Series(Some(d)) => write!(f, "series({})", dim_name(*d))?,
            Base::Choice(o) => write!(f, "choice({})", o.join("|"))?,
            Base::Bool => f.write_str("bool")?,
            Base::Color => f.write_str("color")?,
            Base::Text => f.write_str("text")?,
            Base::Fn(n) => write!(f, "fn({n})")?,
            Base::Node => f.write_str("node")?,
            Base::List(t) => write!(f, "list({t})")?,
            Base::Record(fields) => {
                f.write_str("record(")?;
                for (i, x) in fields.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{}: {}", x.name, x.ty)?;
                    if let Some(d) = &x.default {
                        write!(f, " = {}", default_text(d))?;
                    }
                }
                f.write_str(")")?;
            }
        }
        if self.auto {
            f.write_str(" | auto")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(t: &str) -> Value {
        Value::parse_quantity(t).unwrap()
    }

    #[test]
    fn the_grammar_round_trips() {
        for t in ["nm", "length", "length in nm", "choice(hidden|shown)", "like(xs) | auto", "fn(1) | auto", "series(length)", "bool", "text", "color", "number", "any", "series",
            "node | auto", "list(number)", "list(record(ys: series, color: color | auto = auto, style: choice(line|dashed) | auto = auto, label: text = ''))", "record(x: number, y: number = 0)"] {
            let ty = Type::parse(t).unwrap_or_else(|e| panic!("{t}: {e}"));
            assert_eq!(Type::parse(&ty.to_string()).unwrap(), ty, "{t} → {ty}");
        }
        assert!(Type::parse("bogus").is_err());
        assert!(Type::parse("seconds in nm").is_err());
        assert!(Type::parse("").unwrap().is_loose());
    }

    #[test]
    fn checks_and_coercions() {
        let none = |_: &str| None;
        let vis = Type::parse("choice(hidden|shown)").unwrap();
        assert_eq!(vis.check(&Value::Str("hidden".into()), &none), Ok(Value::Enum("hidden".into())));
        assert!(vis.check(&Value::Str("hiden".into()), &none).unwrap_err().contains("hidden, shown"));
        let nm = Type::parse("nm").unwrap();
        assert_eq!(nm.check(&Value::Number(1550.0), &none).unwrap().as_quantity().unwrap().1, Dim::LENGTH, "a bare number is in nm");
        assert!(nm.check(&q("3 s"), &none).is_err());
        let range = Type::parse("like(xs) | auto").unwrap();
        let xs = |n: &str| (n == "xs").then(|| Value::series(vec![0.0, 1.0], Dim::LENGTH));
        assert!(range.check(&q("2 mm"), &xs).is_ok());
        assert!(range.check(&Value::Number(0.0), &xs).unwrap_err().contains("xs's unit"));
        let plain = |n: &str| (n == "xs").then(|| Value::series(vec![0.0, 1.0], Dim::NONE));
        assert!(range.check(&q("2 mm"), &plain).is_ok(), "plain data has no unit to match");
        assert!(range.check(&Value::Number(f64::NAN), &xs).is_ok(), "auto");
        assert!(range.check(&Value::Str("auto".into()), &xs).unwrap().as_f64().unwrap().is_nan());
    }

    #[test]
    fn lists_and_records_check_their_items_and_fill_defaults() {
        let none = |_: &str| None;
        let t = Type::parse("list(record(ys: series, style: choice(line|dashed) | auto = auto, label: text = ''))").unwrap();
        let one = Value::record("record", [("ys", Value::series(vec![1.0, 2.0], Dim::NONE))]);
        let got = t.check(&one, &none).unwrap();
        let first = &got.elements().unwrap()[0];
        assert!(first.field("style").unwrap().as_f64().unwrap().is_nan(), "a default fills a field left out");
        assert_eq!(first.field("label"), Some(&Value::Str(String::new())));
        let bad = Value::list(vec![Value::record("record", [("ys", Value::series(vec![1.0], Dim::NONE)), ("style", Value::Str("wiggly".into()))])]);
        assert!(t.check(&bad, &none).unwrap_err().contains("item 0: style"));
        let extra = Value::record("record", [("ys", Value::series(vec![1.0], Dim::NONE)), ("colour", Value::Str("red".into()))]);
        assert!(t.check(&extra, &none).unwrap_err().contains("no field colour"));
        assert!(t.check(&Value::record("record", [("label", Value::Str("a".into()))]), &none).unwrap_err().contains("needs field ys"));
        assert_eq!(t.typescript(), "{ ys: number[]; style?: 'line' | 'dashed' | 'auto'; label?: string }[]");
    }

    #[test]
    fn a_list_of_records_is_edited_item_by_item() {
        let t = Type::parse("list(record(x: number, label: text = '', style: choice(dashed|solid) = 'dashed'))").unwrap();
        let empty = Value::list(Vec::new());
        let one = t.edit_list(&empty, &ListEdit::Add).unwrap();
        let two = t.edit_list(&one, &ListEdit::Add).unwrap();
        let set = t.edit_list(&two, &ListEdit::Set { index: 1, field: "x".into(), text: "2 * 3".into() }).unwrap();
        let set = t.edit_list(&set, &ListEdit::Set { index: 1, field: "label".into(), text: "peak".into() }).unwrap();
        assert_eq!(set.elements().unwrap()[1].field("x"), Some(&Value::Number(6.0)));
        assert!(t.edit_list(&set, &ListEdit::Set { index: 0, field: "style".into(), text: "wiggly".into() }).unwrap_err().contains("style"));
        let moved = t.edit_list(&set, &ListEdit::Move { index: 1, to: 0 }).unwrap();
        assert_eq!(moved.elements().unwrap()[0].field("label"), Some(&Value::Str("peak".into())));
        let gone = t.edit_list(&moved, &ListEdit::Remove { index: 0 }).unwrap();
        assert_eq!(gone.len(), Some(1));
        assert!(t.edit_list(&gone, &ListEdit::Remove { index: 3 }).is_err());
    }

    #[test]
    fn connections_are_gradual() {
        let t = |s: &str| Type::parse(s).unwrap();
        assert!(Type::ANY.feeds(&t("nm")).is_ok(), "loose into typed: checked on arrival");
        assert!(t("nm").feeds(&Type::ANY).is_ok());
        assert!(t("mm").feeds(&t("length")).is_ok());
        assert!(t("s").feeds(&t("length")).is_err());
        assert!(t("choice(a)").feeds(&t("choice(a|b)")).is_ok());
        assert!(t("choice(a|c)").feeds(&t("choice(a|b)")).is_err());
        assert!(t("list(record(x: number))").feeds(&t("list(record(x: number, y: number = 0))")).is_ok(), "a defaulted field may be missing");
        assert!(t("list(record(y: number))").feeds(&t("list(record(x: number))")).is_err());
    }
}

/// The declared type of `leaf`, if it is a boundary leaf with one: an
/// entity's argument (its definition's input `port.datatype`), or a port's
/// signal (the port's own, copied from its spec). The entity whose
/// arguments `like(…)` reads comes with it.
pub fn declared(doc: Tree<'_>, leaf: crate::expr::Leaf) -> Option<(Type, crate::id::NodeId)> {
    use crate::facet::{FacetKind, Port};
    let parse = |p: &Port| p.datatype.constant().and_then(|v| v.as_str()).filter(|t| !t.trim().is_empty()).and_then(|t| Type::parse(t).ok());
    match leaf.path.facet {
        FacetKind::Args => {
            let def = crate::expand::linked_definition(doc, leaf.node).or_else(|| {
                doc.get::<crate::facet::Instance>(leaf.node).and_then(|i| i.def.constant()).and_then(|v| v.as_ref())
            })?;
            let spec = doc.children_named(def, leaf.path.field).into_iter().find(|&c| doc.get::<Port>(c).is_some())?;
            Some((parse(doc.get::<Port>(spec)?)?, leaf.node))
        }
        FacetKind::Port if leaf.path.field == "signal" => {
            let ty = parse(doc.get::<Port>(leaf.node)?)?;
            let owner = doc.live(leaf.node).and_then(|n| n.parent).unwrap_or(leaf.node);
            Some((ty, owner))
        }
        _ => None,
    }
}
