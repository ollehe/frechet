//! Semantic analysis (phase 2): name resolution and set checking.
//!
//! AST in, resolved tree (`hir`) out. Errors are collected, not fatal: a
//! failed expression gets `Set::Error`, which is compatible with everything,
//! so one mistake doesn't cascade. Rules: LANGUAGE.md A5–A15; design:
//! DESIGN.md, "Semantic analysis".

mod exhaust;
#[cfg(test)]
mod tests;

use crate::ast::{
    self, BinOp, ExprKind as E, Ident, Item, Params, PatKind as P, SetKind, StmtKind, UnOp,
};
use crate::diag::{Diagnostic, Span};
use crate::hir::{
    self, Builtin, Conversion, DefId, Derivative, ExprKind as H, Failure, PatKind, VarId,
};
use crate::modules::Module;
use crate::sets::{Predicate, Set};
use std::collections::{HashMap, HashSet};
use std::mem::{replace, take};
use std::rc::Rc;

const PRELUDE: &str = include_str!("prelude.fr");
/// Value names that can't be bound or redefined.
const RESERVED: [&str; 4] = ["unit", "tangent", "adjoint", "gradient"];

/// Checks a single file without imports. See `check_modules`.
pub fn check(program: &ast::Program) -> (Option<hir::Program>, Vec<Diagnostic>) {
    let module = Module {
        name: "main".into(),
        ast: program.clone(),
        imports: Vec::new(),
    };
    check_modules(std::slice::from_ref(&module))
}

/// Checks a loaded program (`modules::load`: dependency order, root last).
/// Returns the resolved program if there were no errors, plus every
/// diagnostic (errors and warnings) either way.
pub fn check_modules(modules: &[Module]) -> (Option<hir::Program>, Vec<Diagnostic>) {
    let prelude = crate::parse_source(PRELUDE).expect("the prelude parses");
    let mut c = Checker::default();
    let (defs, globals, main) = c.run(&prelude, modules);
    let diags = take(&mut c.diags);
    let ok = !diags.iter().any(Diagnostic::is_error);
    let program = ok.then_some(hir::Program {
        vars: c.vars,
        defs,
        globals,
        main,
    });
    (program, diags)
}

#[derive(Default)]
enum State<T> {
    #[default]
    Unresolved,
    InProgress,
    Done(T),
}

/// A `set` declaration, resolved on first use.
struct SetSlot<'a> {
    name: String,
    ast: &'a ast::SetExpr,
    module: usize,
    /// The `def` whose `where` clause declares it.
    owner: Option<DefId>,
    state: State<Set>,
}

struct DefSlot<'a> {
    ast: &'a ast::DefDecl,
    module: usize,
    sig: State<(Set, Set)>,
}

/// What a value name refers to.
enum Value {
    Var(VarId),
    Def(DefId),
    Builtin(Builtin, Set),
    Unit,
    /// `tangent`, `adjoint` or `gradient` not applied to anything.
    Derivative,
    /// Unresolved; already reported.
    None,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    Def(DefId),
    /// A top-level `let`, by position in `Checker::tops`.
    Top(usize),
    /// A predicate set's predicate, by `Predicate::id`.
    Pred(usize),
}

/// One file's names.
#[derive(Default)]
struct ModScope {
    name: String,
    sets: HashMap<String, usize>,
    defs: HashMap<String, DefId>,
    /// Its top-level `let`s, as indices into `Checker::tops`.
    tops: Vec<usize>,
    /// Names its top-level `let`s bind.
    top_names: HashSet<String>,
    /// `import a.b;` makes `b` → that module.
    imports: HashMap<String, usize>,
    /// `import a.b.{x};` makes `x` a set or value of that module.
    use_sets: HashMap<String, usize>,
    use_values: HashMap<String, usize>,
}

/// What a `def`, top-level item or predicate refers to, for the init-order check.
#[derive(Default)]
struct Refs {
    globals: Vec<VarId>,
    defs: Vec<DefId>,
}

#[derive(Clone, Copy)]
enum Mode {
    Let { mutable: bool },
    Match,
}

/// Names bound by the first alternative of an or-pattern; later ones must bind the same.
struct OrBinds {
    names: HashMap<String, VarId>,
    seen: HashSet<String>,
}

#[derive(Default)]
struct Checker<'a> {
    diags: Vec<Diagnostic>,
    // Sets.
    slots: Vec<SetSlot<'a>>,
    prelude_sets: HashMap<String, usize>,
    def_where: Vec<HashMap<String, usize>>,
    next_pred: usize,
    // Values.
    vars: Vec<hir::Var>,
    scopes: Vec<HashMap<String, VarId>>,
    mods: Vec<ModScope>,
    /// The module being checked; `usize::MAX` for the prelude.
    module: usize,
    root: usize,
    /// Top-level `let`s of all modules, in evaluation order.
    tops: Vec<&'a ast::Let>,
    top_module: Vec<usize>,
    /// Names each top-level `let` binds, known before it's checked.
    top_names: Vec<HashSet<String>>,
    top_bindings: Vec<HashMap<String, VarId>>,
    top_state: Vec<State<()>>,
    top_out: Vec<Option<hir::Global>>,
    /// Which top-level `let` binds a variable.
    global_of: HashMap<VarId, usize>,
    defs: Vec<DefSlot<'a>>,
    builtins: HashMap<&'static str, (Builtin, Set)>,
    // Context.
    where_sets: Option<DefId>,
    loop_depth: usize,
    owner: Option<Owner>,
    refs: HashMap<Owner, Refs>,
    or_binds: Vec<OrBinds>,
    /// Variables bound inside functions, and those read.
    locals: Vec<VarId>,
    used: HashSet<VarId>,
}

fn is_snake(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

fn is_camel(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase()) && s.chars().all(|c| c.is_ascii_alphanumeric())
}

fn derivative_name(name: &str) -> Option<Derivative> {
    match name {
        "tangent" => Some(Derivative::Tangent),
        "adjoint" => Some(Derivative::Adjoint),
        "gradient" => Some(Derivative::Gradient),
        _ => None,
    }
}

fn primitive_set(name: &str) -> Option<Set> {
    Some(match name {
        "int" => Set::Int,
        "real" => Set::Real,
        "bool" => Set::Bool,
        "string" => Set::Str,
        "Unit" => Set::Unit,
        "Empty" => Set::Empty,
        _ => return None,
    })
}

/// `print` can show it: no functions inside.
fn printable(set: &Set) -> bool {
    match set.carrier() {
        Set::Product(sets) => sets.iter().all(printable),
        Set::Record(fields) => fields.iter().all(|(_, s)| printable(s)),
        Set::Function(..) | Set::Empty => false,
        _ => true,
    }
}

/// Names a pattern binds.
fn pattern_names(p: &ast::Pattern, out: &mut HashSet<String>) {
    match &p.kind {
        P::Bind(id) | P::Typed(id, _) => {
            out.insert(id.name.clone());
        }
        P::Tuple(ps) | P::Or(ps) => ps.iter().for_each(|p| pattern_names(p, out)),
        P::Record(_, fields) => {
            for (n, p) in fields {
                match p {
                    Some(p) => pattern_names(p, out),
                    None => {
                        out.insert(n.name.clone());
                    }
                }
            }
        }
        _ => {}
    }
}

fn mk(kind: H, set: Set, span: Span) -> hir::Expr {
    hir::Expr { kind, set, span }
}

fn error_expr(span: Span) -> hir::Expr {
    mk(H::Unit, Set::Error, span)
}

fn block_set(b: &hir::Block) -> Set {
    b.result.as_ref().map_or(Set::Unit, |r| r.set.clone())
}

impl<'a> Checker<'a> {
    fn error(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::new(span, msg));
    }

    fn warn(&mut self, span: Span, msg: impl Into<String>) {
        self.diags.push(Diagnostic::warning(span, msg));
    }

    fn warn_snake(&mut self, id: &Ident) {
        if !is_snake(&id.name) {
            self.warn(id.span, format!("`{}` should be snake_case", id.name));
        }
    }

    fn warn_camel(&mut self, id: &Ident) {
        if !is_camel(&id.name) {
            self.warn(id.span, format!("set `{}` should be CamelCase", id.name));
        }
    }

    // Driver

    fn run(
        &mut self,
        prelude: &'a ast::Program,
        modules: &'a [Module],
    ) -> (Vec<hir::Def>, Vec<hir::Global>, Option<DefId>) {
        self.module = usize::MAX;
        for item in &prelude.items {
            if let Item::Set(s) = item {
                let i = self.add_slot(&s.name.name, &s.set, None);
                self.prelude_sets.insert(s.name.name.clone(), i);
            }
        }
        self.add_builtins();

        self.root = modules.len() - 1;
        for (m, module) in modules.iter().enumerate() {
            self.mods.push(ModScope {
                name: module.name.clone(),
                ..ModScope::default()
            });
            self.module = m;
            for item in &module.ast.items {
                match item {
                    Item::Set(s) => self.declare_set(s),
                    Item::Def(d) => self.declare_def(d),
                    Item::Let(l) => self.declare_top(l),
                    Item::Import(_) => {}
                }
            }
            let mut targets = module.imports.iter();
            for item in &module.ast.items {
                if let Item::Import(imp) = item {
                    match targets.next() {
                        Some(&t) => self.declare_import(imp, t),
                        None => self.error(
                            imp.span,
                            "`import` needs the program loaded from files; run `frechet <file> --check`",
                        ),
                    }
                }
            }
        }
        // Resolve everything up front, so errors in unused declarations show too.
        for i in 0..self.slots.len() {
            self.resolve_slot(i);
        }
        for d in 0..self.defs.len() {
            let sig = self.signature(d);
            let name = &self.defs[d].ast.name;
            if name.name == "main" && sig != (Set::Unit, Set::Unit) && !sig.0.is_error() {
                self.error(name.span, "`main` must be a `Unit -> Unit`");
            }
        }
        for i in 0..self.tops.len() {
            self.ensure_top(i);
        }
        let defs = (0..self.defs.len()).map(|d| self.def_body(d)).collect();
        self.check_init_order();
        self.warn_unused();
        let tops = take(&mut self.top_out).into_iter().flatten().collect();
        let main = self.mods[self.root].defs.get("main").copied();
        (defs, tops, main)
    }

    fn add_builtins(&mut self) {
        let pos = self.resolve_slot(self.prelude_sets["Pos"]);
        let nonneg = self.resolve_slot(self.prelude_sets["Nonneg"]);
        for b in Builtin::ALL {
            let (dom, cod) = match b {
                Builtin::Sqrt => (nonneg.clone(), nonneg.clone()),
                Builtin::Log => (pos.clone(), Set::Real),
                Builtin::Exp | Builtin::Abs => (Set::Real, nonneg.clone()),
                // `print` takes any printable value; see `print`.
                Builtin::Print => (Set::Error, Set::Unit),
                Builtin::ReadReal => (Set::Unit, Set::Real),
                Builtin::ReadInt => (Set::Unit, Set::Int),
                Builtin::ReadLine => (Set::Unit, Set::Str),
                _ => (Set::Real, Set::Real),
            };
            self.builtins.insert(b.name(), (b, Set::function(dom, cod)));
        }
    }

    fn add_slot(&mut self, name: &str, ast: &'a ast::SetExpr, owner: Option<DefId>) -> usize {
        self.slots.push(SetSlot {
            name: name.to_string(),
            ast,
            module: self.module,
            owner,
            state: State::Unresolved,
        });
        self.slots.len() - 1
    }

    /// Checks a set name being declared; false if it can't be used.
    fn set_name_ok(&mut self, id: &Ident) -> bool {
        if primitive_set(&id.name).is_some() {
            self.error(
                id.span,
                format!("`{}` is a primitive set and can't be redefined", id.name),
            );
            return false;
        }
        self.warn_camel(id);
        true
    }

    fn declare_set(&mut self, s: &'a ast::SetDecl) {
        if !self.set_name_ok(&s.name) {
            return;
        }
        if self.mods[self.module].sets.contains_key(&s.name.name) {
            self.error(
                s.name.span,
                format!("set `{}` is already defined", s.name.name),
            );
            return;
        }
        let i = self.add_slot(&s.name.name, &s.set, None);
        self.mods[self.module].sets.insert(s.name.name.clone(), i);
    }

    fn declare_def(&mut self, d: &'a ast::DefDecl) {
        let id = self.defs.len();
        let name = &d.name;
        if RESERVED.contains(&name.name.as_str()) {
            self.error(name.span, format!("`{}` is reserved", name.name));
        } else if self.mods[self.module].defs.contains_key(&name.name) {
            self.error(
                name.span,
                format!("function `{}` is already defined", name.name),
            );
        } else {
            self.warn_snake(name);
            self.mods[self.module].defs.insert(name.name.clone(), id);
        }
        let mut wheres = HashMap::new();
        for (n, set) in &d.where_sets {
            if !self.set_name_ok(n) {
                continue;
            }
            if wheres.contains_key(&n.name) {
                self.error(
                    n.span,
                    format!("set `{}` is already defined in this `where`", n.name),
                );
                continue;
            }
            wheres.insert(n.name.clone(), self.add_slot(&n.name, set, Some(id)));
        }
        self.def_where.push(wheres);
        self.defs.push(DefSlot {
            ast: d,
            module: self.module,
            sig: State::Unresolved,
        });
    }

    fn declare_import(&mut self, imp: &ast::Import, target: usize) {
        let m = self.module;
        let Some(names) = &imp.names else {
            let alias = imp.path.last().expect("a path");
            if self.mods[m]
                .imports
                .insert(alias.name.clone(), target)
                .is_some()
            {
                self.error(alias.span, format!("`{}` is already imported", alias.name));
            }
            return;
        };
        for n in names {
            let own = &self.mods[m];
            if own.sets.contains_key(&n.name)
                || own.defs.contains_key(&n.name)
                || own.top_names.contains(&n.name)
            {
                self.error(
                    n.span,
                    format!("`{}` is already defined in this file", n.name),
                );
                continue;
            }
            let t = &self.mods[target];
            if let Some(&slot) = t.sets.get(&n.name) {
                self.mods[m].use_sets.insert(n.name.clone(), slot);
            } else if t.defs.contains_key(&n.name) || t.top_names.contains(&n.name) {
                self.mods[m].use_values.insert(n.name.clone(), target);
            } else {
                let msg = format!("module `{}` has no `{}`", t.name, n.name);
                self.error(n.span, msg);
            }
        }
    }

    /// Runs `f` as if at the top level of `module`, inside `def` `where_sets`.
    fn in_context<T>(
        &mut self,
        where_sets: Option<DefId>,
        module: usize,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let saved = (
            replace(&mut self.module, module),
            replace(&mut self.where_sets, where_sets),
            take(&mut self.scopes),
            replace(&mut self.loop_depth, 0),
            self.owner.take(),
            take(&mut self.or_binds),
        );
        let result = f(self);
        (
            self.module,
            self.where_sets,
            self.scopes,
            self.loop_depth,
            self.owner,
            self.or_binds,
        ) = saved;
        result
    }

    // Sets

    fn resolve_slot(&mut self, i: usize) -> Set {
        match &self.slots[i].state {
            State::Done(s) => return s.clone(),
            State::InProgress => {
                let (name, span) = (self.slots[i].name.clone(), self.slots[i].ast.span);
                self.error(span, format!("set `{name}` is defined in terms of itself"));
                return Set::Error;
            }
            State::Unresolved => {}
        }
        self.slots[i].state = State::InProgress;
        let slot = &self.slots[i];
        let (ast, owner, module, name) = (slot.ast, slot.owner, slot.module, slot.name.clone());
        let set = self.in_context(owner, module, |c| c.set_expr(ast, Some(&name)));
        self.slots[i].state = State::Done(set.clone());
        set
    }

    /// `name` names a predicate set declared directly, for display.
    fn set_expr(&mut self, s: &'a ast::SetExpr, name: Option<&str>) -> Set {
        match &s.kind {
            SetKind::Named(id) => self.named_set(id),
            SetKind::Predicate { var, base, pred } => {
                let base = self.set_expr(base, None);
                self.next_pred += 1;
                let id = self.next_pred;
                let saved = (take(&mut self.scopes), self.owner.replace(Owner::Pred(id)));
                self.scopes.push(HashMap::new());
                let v = self.bind(var, base.clone(), false);
                let p = self.expr(pred);
                self.expect_bool(&p);
                (self.scopes, self.owner) = saved;
                let name = name.map_or_else(
                    || format!("{{ {} in {base} : {pred} }}", var.name),
                    String::from,
                );
                Set::Predicate(Rc::new(Predicate {
                    id,
                    name,
                    base,
                    var: v,
                    pred: p,
                }))
            }
            SetKind::Product(sets) => {
                Set::Product(sets.iter().map(|s| self.set_expr(s, None)).collect())
            }
            SetKind::Record(fields) => {
                let mut out: Vec<(String, Set)> = Vec::new();
                for (n, set) in fields {
                    self.warn_snake(n);
                    let set = self.set_expr(set, None);
                    if out.iter().any(|(m, _)| m == &n.name) {
                        self.error(n.span, format!("field `{}` appears twice", n.name));
                    } else {
                        out.push((n.name.clone(), set));
                    }
                }
                out.sort_by(|a, b| a.0.cmp(&b.0));
                Set::Record(out)
            }
            SetKind::Function(a, b) => {
                let a = self.set_expr(a, None);
                Set::function(a, self.set_expr(b, None))
            }
        }
    }

    fn named_set(&mut self, name: &ast::SetName) -> Set {
        let id = &name.name;
        let n = id.name.as_str();
        if let Some(q) = &name.module {
            let Some(target) = self.module_named(&q.name) else {
                self.error(q.span, format!("unknown module `{}`", q.name));
                return Set::Error;
            };
            return match self.mods[target].sets.get(n).copied() {
                Some(i) => self.resolve_slot(i),
                None => {
                    let msg = format!("module `{}` has no set `{n}`", q.name);
                    self.error(id.span, msg);
                    Set::Error
                }
            };
        }
        if let Some(s) = primitive_set(n) {
            return s;
        }
        if matches!(n, "byte" | "codepoint") {
            self.error(id.span, format!("`{n}` is not supported yet"));
            return Set::Error;
        }
        let scope = self.mods.get(self.module);
        let slot = self
            .where_sets
            .and_then(|d| self.def_where[d].get(n))
            .or_else(|| scope.and_then(|s| s.sets.get(n)))
            .or_else(|| scope.and_then(|s| s.use_sets.get(n)))
            .or_else(|| self.prelude_sets.get(n))
            .copied();
        if let Some(i) = slot {
            return self.resolve_slot(i);
        }
        let msg = if self.is_value_name(n) {
            format!("`{n}` is a value, not a set")
        } else {
            format!("unknown set `{n}`")
        };
        self.error(id.span, msg);
        Set::Error
    }

    /// The module imported (qualified) as `name` in the current module.
    fn module_named(&self, name: &str) -> Option<usize> {
        self.mods.get(self.module)?.imports.get(name).copied()
    }

    /// `n` names a value in the current scope (without resolving it).
    fn is_value_name(&self, n: &str) -> bool {
        let scope = self.mods.get(self.module);
        self.scopes.iter().any(|s| s.contains_key(n))
            || scope.is_some_and(|s| {
                s.top_names.contains(n) || s.defs.contains_key(n) || s.use_values.contains_key(n)
            })
            || self.builtins.contains_key(n)
            || RESERVED.contains(&n)
    }

    fn signature(&mut self, d: DefId) -> (Set, Set) {
        match &self.defs[d].sig {
            State::Done(sig) => return sig.clone(),
            // A cycle through a set; reported where the set re-enters.
            State::InProgress => return (Set::Error, Set::Error),
            State::Unresolved => {}
        }
        self.defs[d].sig = State::InProgress;
        let (ast, module) = (self.defs[d].ast, self.defs[d].module);
        let sig = match self.in_context(Some(d), module, |c| c.set_expr(&ast.sig, None)) {
            Set::Function(a, b) => (*a, *b),
            _ => (Set::Error, Set::Error),
        };
        self.defs[d].sig = State::Done(sig.clone());
        sig
    }

    // Declarations

    fn declare_top(&mut self, l: &'a ast::Let) {
        let mut names = HashSet::new();
        pattern_names(&l.pat, &mut names);
        let scope = &mut self.mods[self.module];
        scope.top_names.extend(names.iter().cloned());
        scope.tops.push(self.tops.len());
        self.tops.push(l);
        self.top_module.push(self.module);
        self.top_names.push(names);
        self.top_bindings.push(HashMap::new());
        self.top_state.push(State::Unresolved);
        self.top_out.push(None);
    }

    /// Checks top-level `let` `i` if it hasn't been yet. They run in order,
    /// but are checked on demand: a set's predicate may read a later one.
    fn ensure_top(&mut self, i: usize) {
        match self.top_state[i] {
            State::Done(()) => return,
            State::InProgress => {
                let span = self.tops[i].span;
                self.error(
                    span,
                    "this `let` depends on itself through a set's predicate",
                );
                return;
            }
            State::Unresolved => {}
        }
        self.top_state[i] = State::InProgress;
        let l = self.tops[i];
        let (pat, value, scope) = self.in_context(None, self.top_module[i], |c| {
            c.owner = Some(Owner::Top(i));
            let value = c.expr(&l.value);
            c.scopes.push(HashMap::new());
            let pat = c.pattern(&l.pat, &value.set, Mode::Let { mutable: false });
            (pat, value, c.scopes.pop().unwrap())
        });
        let module = self.top_module[i];
        for (name, &v) in &scope {
            if self.mods[module].defs.contains_key(name) {
                let span = self.vars[v].span;
                self.error(span, format!("`{name}` is already a function"));
            }
            self.global_of.insert(v, i);
        }
        self.top_bindings[i] = scope;
        self.top_out[i] = Some(hir::Global {
            pat,
            value,
            span: l.span,
        });
        self.top_state[i] = State::Done(());
    }

    /// The top-level variable `n` of module `m`. A top-level `let` sees only
    /// earlier ones; functions and sets see all.
    fn lookup_global_in(&mut self, m: usize, n: &str) -> Option<VarId> {
        let limit = match self.owner {
            Some(Owner::Top(i)) => i,
            _ => usize::MAX,
        };
        let scope = self.mods.get(m)?;
        if !scope.top_names.contains(n) {
            return None;
        }
        let tops: Vec<usize> = scope.tops.iter().copied().filter(|&j| j < limit).collect();
        for j in tops.into_iter().rev() {
            if self.top_names[j].contains(n) {
                self.ensure_top(j);
                if let Some(&v) = self.top_bindings[j].get(n) {
                    return Some(v);
                }
            }
        }
        None
    }

    fn def_body(&mut self, d: DefId) -> hir::Def {
        let (dom, cod) = self.signature(d);
        let (ast, module) = (self.defs[d].ast, self.defs[d].module);
        // Functions of imported modules get qualified names: `stats.ncdf`.
        let name = if module == self.root {
            ast.name.name.clone()
        } else {
            format!("{}.{}", self.mods[module].name, ast.name.name)
        };
        self.in_context(Some(d), module, |c| {
            c.owner = Some(Owner::Def(d));
            c.scopes.push(HashMap::new());
            let param = c.params(&ast.body.params, &dom, ast.body.span);
            let body = c.expr(&ast.body.body);
            let body = c.coerce(body, &cod, Failure::Range);
            hir::Def {
                name,
                domain: dom,
                codomain: cod,
                param,
                body,
                span: ast.span,
            }
        })
    }

    fn params(&mut self, params: &'a Params, dom: &Set, span: Span) -> hir::Pattern {
        match params {
            Params::Name(id, ann) => {
                if let Some(ann) = ann {
                    let t = self.set_expr(ann, None);
                    if t != *dom && !t.is_error() && !dom.is_error() {
                        self.error(
                            ann.span,
                            format!("the parameter's set `{t}` doesn't match the domain `{dom}`"),
                        );
                    }
                }
                hir::Pattern {
                    kind: PatKind::Bind(self.bind(id, dom.clone(), false)),
                    span: id.span,
                }
            }
            Params::Tuple(ids) => {
                let sets = match dom.carrier() {
                    Set::Product(sets) if sets.len() == ids.len() => sets.clone(),
                    Set::Error => vec![Set::Error; ids.len()],
                    _ => {
                        self.error(
                            span,
                            format!(
                                "`({}) |->` takes {} components, but the domain is `{dom}`",
                                ids.iter()
                                    .map(|i| i.name.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", "),
                                ids.len()
                            ),
                        );
                        vec![Set::Error; ids.len()]
                    }
                };
                let ps = ids
                    .iter()
                    .zip(sets)
                    .map(|(id, s)| hir::Pattern {
                        kind: PatKind::Bind(self.bind(id, s, false)),
                        span: id.span,
                    })
                    .collect();
                hir::Pattern {
                    kind: PatKind::Tuple(ps),
                    span,
                }
            }
        }
    }

    /// Top-level items run in order and may only use earlier ones, also
    /// through the functions they call and the sets they check (A12).
    fn check_init_order(&mut self) {
        for i in 0..self.tops.len() {
            let Some(r) = self.refs.get(&Owner::Top(i)) else {
                continue;
            };
            // (variable, function that reads it, if not read directly)
            let mut late: Vec<(VarId, Option<DefId>)> = r
                .globals
                .iter()
                .filter(|v| self.global_of[v] >= i)
                .map(|&v| (v, None))
                .collect();
            let mut stack = r.defs.clone();
            let mut seen = HashSet::new();
            while let Some(d) = stack.pop() {
                if !seen.insert(d) {
                    continue;
                }
                if let Some(rd) = self.refs.get(&Owner::Def(d)) {
                    late.extend(
                        rd.globals
                            .iter()
                            .filter(|v| self.global_of[v] >= i)
                            .map(|&v| (v, Some(d))),
                    );
                    stack.extend(&rd.defs);
                }
            }
            late.dedup_by_key(|(v, _)| *v);
            for (v, d) in late {
                let how = match d {
                    Some(d) => format!("calls `{}`, which reads it", self.defs[d].ast.name.name),
                    None => "checks a set whose predicate reads it".to_string(),
                };
                let msg = format!(
                    "`{}` is used before it's defined: this `let` {how}",
                    self.vars[v].name
                );
                self.error(self.tops[i].span, msg);
            }
        }
    }

    /// Variables of functions that are never used. `_name` opts out, as in Rust.
    fn warn_unused(&mut self) {
        for v in take(&mut self.locals) {
            let var = &self.vars[v];
            if !self.used.contains(&v) && !var.name.starts_with('_') {
                let msg = format!(
                    "`{}` is never used; name it `_{}` if that's intended",
                    var.name, var.name
                );
                self.warn(var.span, msg);
            }
        }
    }

    /// A runtime check against `set` evaluates its predicates, so the current
    /// owner reads whatever they read.
    fn record_set_use(&mut self, set: &Set) {
        match set {
            Set::Predicate(p) => {
                if let Some(r) = self.refs.get(&Owner::Pred(p.id)) {
                    let (globals, defs) = (r.globals.clone(), r.defs.clone());
                    if let Some(o) = self.owner {
                        let mine = self.refs.entry(o).or_default();
                        mine.globals.extend(globals);
                        mine.defs.extend(defs);
                    }
                }
                self.record_set_use(&p.base.clone());
            }
            Set::Product(sets) => sets.iter().for_each(|s| self.record_set_use(s)),
            Set::Record(fields) => fields.iter().for_each(|(_, s)| self.record_set_use(s)),
            _ => {}
        }
    }

    // Names

    fn record_ref(&mut self, global: Option<VarId>, def: Option<DefId>) {
        if let Some(o) = self.owner {
            let r = self.refs.entry(o).or_default();
            r.globals.extend(global);
            r.defs.extend(def);
        }
    }

    fn lookup_value(&mut self, id: &Ident) -> Value {
        let n = id.name.as_str();
        if let Some(&v) = self.scopes.iter().rev().find_map(|s| s.get(n)) {
            self.used.insert(v);
            return Value::Var(v);
        }
        if let Some(v) = self.lookup_global_in(self.module, n) {
            self.record_ref(Some(v), None);
            return Value::Var(v);
        }
        let scope = self.mods.get(self.module);
        if let Some(d) = scope.and_then(|s| s.defs.get(n)).copied() {
            return self.def_value(d, id);
        }
        if let Some(m) = scope.and_then(|s| s.use_values.get(n)).copied() {
            return self.lookup_member(m, id);
        }
        if let Some((b, set)) = self.builtins.get(n) {
            let (b, set) = (*b, set.clone());
            if b.is_io() && !self.in_main() {
                self.error(
                    id.span,
                    format!("`{n}` can only be used in `main`; other functions are pure"),
                );
                return Value::None;
            }
            return Value::Builtin(b, set);
        }
        if n == "unit" {
            return Value::Unit;
        }
        if derivative_name(n).is_some() {
            return Value::Derivative;
        }
        let scope = self.mods.get(self.module);
        let is_set = primitive_set(n).is_some()
            || scope.is_some_and(|s| s.sets.contains_key(n) || s.use_sets.contains_key(n))
            || self.prelude_sets.contains_key(n)
            || self
                .where_sets
                .is_some_and(|d| self.def_where[d].contains_key(n));
        let msg = if is_set {
            format!("`{n}` is a set, not a value")
        } else if self.module_named(n).is_some() {
            format!("`{n}` is a module; use `{n}.name`")
        } else {
            format!("unknown name `{n}`")
        };
        self.error(id.span, msg);
        Value::None
    }

    /// `id` in module `m`, as in `stats.ncdf`.
    fn lookup_member(&mut self, m: usize, id: &Ident) -> Value {
        if let Some(v) = self.lookup_global_in(m, &id.name) {
            self.record_ref(Some(v), None);
            return Value::Var(v);
        }
        if let Some(&d) = self.mods[m].defs.get(&id.name) {
            return self.def_value(d, id);
        }
        let msg = format!("module `{}` has no `{}`", self.mods[m].name, id.name);
        self.error(id.span, msg);
        Value::None
    }

    fn def_value(&mut self, d: DefId, id: &Ident) -> Value {
        if self.defs[d].ast.name.name == "main" {
            self.error(
                id.span,
                "`main` is the program's entry point; it can't be called or used as a value",
            );
            return Value::None;
        }
        self.record_ref(None, Some(d));
        Value::Def(d)
    }

    /// IO is allowed only in `main` (A14).
    fn in_main(&self) -> bool {
        matches!(self.owner, Some(Owner::Def(d)) if self.defs[d].ast.name.name == "main")
    }

    /// Declares a variable in the current scope. `_` declares nothing visible.
    fn bind(&mut self, id: &Ident, set: Set, mutable: bool) -> VarId {
        if RESERVED.contains(&id.name.as_str()) {
            self.error(id.span, format!("`{}` is reserved", id.name));
        } else {
            self.warn_snake(id);
        }
        if let Some(ob) = self.or_binds.last_mut() {
            if let Some(&v) = ob.names.get(&id.name) {
                ob.seen.insert(id.name.clone());
                if self.vars[v].set != set {
                    let msg = format!(
                        "`{}` is a `{set}` here but a `{}` in the first alternative",
                        id.name, self.vars[v].set
                    );
                    self.error(id.span, msg);
                }
                return v;
            }
            self.error(
                id.span,
                format!("`{}` isn't bound in the first alternative", id.name),
            );
        }
        let v = self.vars.len();
        if matches!(self.owner, Some(Owner::Def(_))) {
            self.locals.push(v);
        }
        self.vars.push(hir::Var {
            name: id.name.clone(),
            set,
            mutable,
            span: id.span,
        });
        if id.name != "_" && self.or_binds.is_empty() {
            self.scopes
                .last_mut()
                .expect("a scope")
                .insert(id.name.clone(), v);
        }
        v
    }

    // Boundaries

    /// A value going into a slot of set `to` (A12): fine if statically a
    /// subset, a runtime `Check` if it may be in `to`, otherwise an error.
    fn coerce(&mut self, e: hir::Expr, to: &Set, failure: Failure) -> hir::Expr {
        if e.set.subset(to) {
            return e;
        }
        let span = e.span;
        if e.set.compatible(to) {
            self.record_set_use(to);
            return mk(H::Check(Box::new(e), failure), to.clone(), span);
        }
        let hint = match (e.set.carrier(), to.carrier()) {
            (Set::Int, Set::Real) => "; convert with `as real`",
            (Set::Real, Set::Int) => "; convert with `as int`",
            _ => "",
        };
        self.error(span, format!("expected `{to}`, found `{}`{hint}", e.set));
        hir::Expr {
            set: to.clone(),
            ..e
        }
    }

    fn expect_bool(&mut self, e: &hir::Expr) {
        if !matches!(e.set.carrier(), Set::Bool | Set::Error) {
            self.error(e.span, format!("expected `bool`, found `{}`", e.set));
        }
    }

    // Expressions

    fn expr(&mut self, e: &'a ast::Expr) -> hir::Expr {
        let span = e.span;
        let (kind, set) = match &e.kind {
            E::Int(v) => (H::Int(*v), Set::Int),
            E::Real(v) => (H::Real(*v), Set::Real),
            E::Bool(v) => (H::Bool(*v), Set::Bool),
            E::Str(s) => (H::Str(s.clone()), Set::Str),
            E::Name(id) => return self.name_expr(id),
            E::Unary(op, x) => {
                let x = self.expr(x);
                let set = match (op, x.set.carrier()) {
                    (_, Set::Error) => Set::Error,
                    (UnOp::Neg, Set::Int) | (UnOp::BitNot, Set::Int) => Set::Int,
                    (UnOp::Neg, Set::Real) => Set::Real,
                    (UnOp::Not, Set::Bool) => Set::Bool,
                    (op, s) => {
                        let msg = format!("`{}` can't be applied to `{s}`", op.as_str());
                        self.error(span, msg);
                        Set::Error
                    }
                };
                (H::Unary(*op, Box::new(x)), set)
            }
            E::Binary(op, l, r) => {
                let (l, r) = (self.expr(l), self.expr(r));
                return self.binary(*op, l, r, span);
            }
            E::Chain(first, rest) => {
                let mut xs = vec![self.expr(first)];
                let mut ops = Vec::new();
                for (op, x) in rest {
                    let x = self.expr(x);
                    self.comparison(*op, xs.last().unwrap(), &x, span);
                    xs.push(x);
                    ops.push(*op);
                }
                (H::Chain(xs, ops), Set::Bool)
            }
            E::In(x, s) => {
                let x = self.expr(x);
                let t = self.set_expr(s, None);
                if !x.set.compatible(&t) {
                    self.error(span, format!("a `{}` is never in `{t}`", x.set));
                }
                self.record_set_use(&t);
                (H::In(Box::new(x), t), Set::Bool)
            }
            E::As(x, s) => return self.cast(x, s, span),
            E::Call(f, arg) => return self.call(f, arg, span),
            E::Field(x, name) => {
                // `stats.ncdf`: a member of an imported module.
                if let E::Name(m) = &x.kind
                    && !self.is_value_name(&m.name)
                    && let Some(target) = self.module_named(&m.name)
                {
                    let value = self.lookup_member(target, name);
                    let e = self.value_expr(value, name);
                    return hir::Expr { span, ..e };
                }
                let x = self.expr(x);
                let (i, set) = self.field(&x.set, name);
                (H::Field(Box::new(x), i), set)
            }
            E::Tuple(xs) => {
                let xs: Vec<_> = xs.iter().map(|x| self.expr(x)).collect();
                let set = Set::Product(xs.iter().map(|x| x.set.clone()).collect());
                (H::Tuple(xs), set)
            }
            E::Record(name, fields) => return self.record(name, fields, span),
            E::Block(b) => {
                let b = self.block(b);
                let set = block_set(&b);
                (H::Block(b), set)
            }
            E::If(c, then, els) => {
                let c = self.expr(c);
                self.expect_bool(&c);
                let t = self.block(then);
                let tset = block_set(&t);
                match els {
                    Some(els) => {
                        let els = self.expr(els);
                        let set = tset.join(&els.set).unwrap_or_else(|| {
                            self.error(
                                span,
                                format!(
                                    "`if` branches have different sets: `{tset}` and `{}`",
                                    els.set
                                ),
                            );
                            Set::Error
                        });
                        (H::If(Box::new(c), t, Some(Box::new(els))), set)
                    }
                    None => {
                        if !tset.subset(&Set::Unit) {
                            self.error(then.span, "an `if` without `else` can't produce a value; add an `else`, or end the block with `;`");
                        }
                        (H::If(Box::new(c), t, None), Set::Unit)
                    }
                }
            }
            E::Match(x, arms) => return self.match_(x, arms, span),
            E::Lambda(_) => {
                self.error(span, "function values (`|->` outside a `def`) aren't supported yet; closures come in phase 8");
                return error_expr(span);
            }
        };
        mk(kind, set, span)
    }

    fn name_expr(&mut self, id: &Ident) -> hir::Expr {
        let value = self.lookup_value(id);
        self.value_expr(value, id)
    }

    fn value_expr(&mut self, value: Value, id: &Ident) -> hir::Expr {
        let span = id.span;
        match value {
            Value::Var(v) => mk(H::Var(v), self.vars[v].set.clone(), span),
            Value::Def(d) => {
                let (a, b) = self.signature(d);
                mk(H::Def(d), Set::function(a, b), span)
            }
            Value::Builtin(Builtin::Print, _) => {
                self.error(span, "`print` must be called directly, as in `print(x)`");
                error_expr(span)
            }
            Value::Builtin(b, set) => mk(H::Builtin(b), set, span),
            Value::Unit => mk(H::Unit, Set::Unit, span),
            Value::Derivative => {
                self.error(
                    span,
                    format!(
                        "`{0}` must be applied to a function, as in `{0}(f)`",
                        id.name
                    ),
                );
                error_expr(span)
            }
            Value::None => error_expr(span),
        }
    }

    fn field(&mut self, set: &Set, name: &Ident) -> (usize, Set) {
        match set.carrier() {
            Set::Record(fields) => match fields.iter().position(|(n, _)| n == &name.name) {
                Some(i) => (i, fields[i].1.clone()),
                None => {
                    self.error(name.span, format!("`{set}` has no field `{}`", name.name));
                    (0, Set::Error)
                }
            },
            Set::Error => (0, Set::Error),
            s => {
                self.error(
                    name.span,
                    format!("`.{}` needs a record, found `{s}`", name.name),
                );
                (0, Set::Error)
            }
        }
    }

    /// Both operands have the same carrier, one of `allowed`; that carrier.
    fn same_carrier(
        &mut self,
        op: BinOp,
        l: &hir::Expr,
        r: &hir::Expr,
        span: Span,
        allowed: &[Set],
    ) -> Set {
        let (a, b) = (l.set.carrier(), r.set.carrier());
        if a.is_error() || b.is_error() {
            return Set::Error;
        }
        if a == b && allowed.contains(a) {
            return a.clone();
        }
        let op = op.as_str();
        let msg = if matches!((a, b), (Set::Int, Set::Real) | (Set::Real, Set::Int))
            && allowed.contains(&Set::Real)
        {
            format!("`{op}` can't mix `int` and `real`; convert one with `as`")
        } else {
            let names: Vec<String> = allowed.iter().map(|s| format!("`{s}`")).collect();
            format!(
                "`{op}` needs {} operands, found `{a}` and `{b}`",
                names.join(" or ")
            )
        };
        self.error(span, msg);
        Set::Error
    }

    fn binary(&mut self, op: BinOp, l: hir::Expr, r: hir::Expr, span: Span) -> hir::Expr {
        use BinOp::*;
        let set = match op {
            Add | Sub | Mul | Div | Rem => {
                self.same_carrier(op, &l, &r, span, &[Set::Int, Set::Real])
            }
            BitOr | BitXor | BitAnd | Shl | Shr => self.same_carrier(op, &l, &r, span, &[Set::Int]),
            And | Or => self.same_carrier(op, &l, &r, span, &[Set::Bool]),
            Eq | Ne | Lt | Le | Gt | Ge => {
                self.comparison(op, &l, &r, span);
                Set::Bool
            }
        };
        mk(H::Binary(op, Box::new(l), Box::new(r)), set, span)
    }

    fn comparison(&mut self, op: BinOp, l: &hir::Expr, r: &hir::Expr, span: Span) {
        if !matches!(op, BinOp::Eq | BinOp::Ne) {
            self.same_carrier(op, l, r, span, &[Set::Int, Set::Real]);
            return;
        }
        match l.set.join(&r.set) {
            None => {
                let msg = format!("can't compare `{}` with `{}`", l.set, r.set);
                self.error(span, msg);
            }
            Some(s) if !s.has_equality() => {
                self.error(span, "functions can't be compared with `==`")
            }
            Some(_) => {}
        }
    }

    fn cast(&mut self, x: &'a ast::Expr, s: &'a ast::SetExpr, span: Span) -> hir::Expr {
        let x = self.expr(x);
        let t = self.set_expr(s, None);
        if x.set.subset(&t) {
            return hir::Expr { set: t, span, ..x };
        }
        if x.set.compatible(&t) {
            self.record_set_use(&t);
            return mk(H::Check(Box::new(x), Failure::Domain), t, span);
        }
        let (conv, to) = match (x.set.carrier(), t.carrier()) {
            (Set::Int, Set::Real) => (Conversion::IntToReal, Set::Real),
            (Set::Real, Set::Int) => (Conversion::RealToInt, Set::Int),
            _ => {
                self.error(span, format!("can't cast `{}` to `{t}`", x.set));
                return error_expr(span);
            }
        };
        let converted = mk(H::Convert(Box::new(x), conv), to, span);
        self.coerce(converted, &t, Failure::Domain)
    }

    fn call(&mut self, f: &'a ast::Expr, arg: &'a ast::Expr, span: Span) -> hir::Expr {
        if let E::Name(id) = &f.kind
            && let Some(d) = derivative_name(&id.name)
        {
            return self.derivative(d, arg, span);
        }
        // `print` is only valid as a direct callee: it takes any printable value.
        let f = match &f.kind {
            E::Name(id) => match self.lookup_value(id) {
                Value::Builtin(Builtin::Print, set) => mk(H::Builtin(Builtin::Print), set, id.span),
                v => self.value_expr(v, id),
            },
            _ => self.expr(f),
        };
        let arg = self.expr(arg);
        if matches!(f.kind, H::Builtin(Builtin::Print)) {
            if !printable(&arg.set) {
                self.error(arg.span, format!("can't print a `{}`", arg.set));
            }
            return mk(H::Call(Box::new(f), Box::new(arg)), Set::Unit, span);
        }
        match f.set.carrier().clone() {
            Set::Function(a, b) => {
                let arg = self.coerce(arg, &a, Failure::Domain);
                mk(H::Call(Box::new(f), Box::new(arg)), *b, span)
            }
            Set::Error => error_expr(span),
            s => {
                self.error(f.span, format!("this is a `{s}`, not a function"));
                error_expr(span)
            }
        }
    }

    /// `tangent(f)`, `adjoint(f)`, `gradient(f)` (A2).
    fn derivative(&mut self, kind: Derivative, arg: &'a ast::Expr, span: Span) -> hir::Expr {
        let f = match &arg.kind {
            E::Name(_) | E::Field(..) => self.expr(arg),
            E::Call(g, inner) if matches!(&g.kind, E::Name(id) if derivative_name(&id.name).is_some()) => {
                self.call(g, inner, arg.span)
            }
            _ => {
                self.error(
                    arg.span,
                    "a derivative takes a function name, as in `tangent(f)`",
                );
                return error_expr(span);
            }
        };
        if f.set.is_error() {
            return error_expr(span);
        }
        if let H::Builtin(b) = f.kind
            && b.is_io()
        {
            self.error(
                arg.span,
                format!("can't differentiate `{}`: it does IO", b.name()),
            );
            return error_expr(span);
        }
        if !matches!(f.kind, H::Def(_) | H::Builtin(_) | H::Derivative(..)) {
            self.error(
                arg.span,
                "a derivative takes a `def` or built-in function, not a variable",
            );
            return error_expr(span);
        }
        let Set::Function(a, b) = f.set.carrier().clone() else {
            return error_expr(span);
        };
        let (Some(ta), Some(tb)) = (a.tangent(), b.tangent()) else {
            self.error(
                arg.span,
                format!(
                    "can't differentiate a `{}`: functions have no tangent space",
                    f.set
                ),
            );
            return error_expr(span);
        };
        let set = match kind {
            Derivative::Tangent => {
                Set::function(Set::Product(vec![*a, ta]), Set::Product(vec![*b, tb]))
            }
            Derivative::Adjoint => {
                Set::function(Set::Product(vec![*a, tb]), Set::Product(vec![*b, ta]))
            }
            Derivative::Gradient => {
                if !matches!(b.carrier(), Set::Real | Set::Error) {
                    self.error(
                        arg.span,
                        format!("`gradient` needs a function returning `real`, found `{b}`"),
                    );
                }
                Set::function(*a, ta)
            }
        };
        mk(H::Derivative(kind, Box::new(f)), set, span)
    }

    fn record(
        &mut self,
        name: &ast::SetName,
        fields: &'a [(Ident, ast::Expr)],
        span: Span,
    ) -> hir::Expr {
        let target = self.named_set(name);
        let decl = match target.carrier() {
            Set::Record(decl) => decl.clone(),
            other => {
                if !other.is_error() {
                    self.error(name.span(), format!("`{name}` is not a record set"));
                }
                for (_, e) in fields {
                    self.expr(e);
                }
                return error_expr(span);
            }
        };
        let mut vals: Vec<Option<hir::Expr>> = vec![None; decl.len()];
        for (n, e) in fields {
            let v = self.expr(e);
            match decl.iter().position(|(m, _)| m == &n.name) {
                None => self.error(n.span, format!("`{name}` has no field `{}`", n.name)),
                Some(i) if vals[i].is_some() => {
                    self.error(n.span, format!("field `{}` is given twice", n.name))
                }
                Some(i) => vals[i] = Some(self.coerce(v, &decl[i].1, Failure::Domain)),
            }
        }
        let missing: Vec<String> = decl
            .iter()
            .zip(&vals)
            .filter(|(_, v)| v.is_none())
            .map(|((n, _), _)| format!("`{n}`"))
            .collect();
        if !missing.is_empty() {
            self.error(
                span,
                format!("missing field {} in `{name}`", missing.join(", ")),
            );
        }
        let vals = vals
            .into_iter()
            .map(|v| v.unwrap_or_else(|| error_expr(span)))
            .collect();
        let rec = mk(H::Record(vals), Set::Record(decl), span);
        self.coerce(rec, &target, Failure::Domain)
    }

    fn match_(&mut self, x: &'a ast::Expr, arms: &'a [ast::Arm], span: Span) -> hir::Expr {
        let x = self.expr(x);
        let mut out = Vec::new();
        let mut set: Option<Set> = None;
        for arm in arms {
            self.scopes.push(HashMap::new());
            let pat = self.pattern(&arm.pat, &x.set, Mode::Match);
            let guard = arm.guard.as_ref().map(|g| {
                let g = self.expr(g);
                self.expect_bool(&g);
                g
            });
            let body = self.expr(&arm.body);
            self.scopes.pop();
            set = Some(match set {
                None => body.set.clone(),
                Some(s) => s.join(&body.set).unwrap_or_else(|| {
                    self.error(
                        body.span,
                        format!("`match` arms have different sets: `{s}` and `{}`", body.set),
                    );
                    Set::Error
                }),
            });
            out.push(hir::Arm { pat, guard, body });
        }
        let report = exhaust::check(
            &out.iter()
                .map(|a| (&a.pat, a.guard.is_some()))
                .collect::<Vec<_>>(),
        );
        if !report.exhaustive && !x.set.is_error() {
            self.error(span, "`match` doesn't cover every value; add a `_` arm");
        }
        for i in report.unreachable {
            self.warn(
                out[i].pat.span,
                "unreachable arm: earlier arms match every value it does",
            );
        }
        mk(H::Match(Box::new(x), out), set.unwrap_or(Set::Empty), span)
    }

    // Statements

    fn block(&mut self, b: &'a ast::Block) -> hir::Block {
        self.scopes.push(HashMap::new());
        let stmts = b.stmts.iter().filter_map(|s| self.stmt(s)).collect();
        let result = b.result.as_ref().map(|r| Box::new(self.expr(r)));
        self.scopes.pop();
        hir::Block { stmts, result }
    }

    fn stmt(&mut self, s: &'a ast::Stmt) -> Option<hir::Stmt> {
        Some(match &s.kind {
            StmtKind::Let(l) => {
                let value = self.expr(&l.value);
                let pat = self.pattern(&l.pat, &value.set, Mode::Let { mutable: l.mutable });
                hir::Stmt::Let(pat, value)
            }
            StmtKind::Assign { target, op, value } => {
                return self.assign(target, *op, value, s.span);
            }
            StmtKind::While(c, body) => {
                let c = self.expr(c);
                self.expect_bool(&c);
                self.loop_depth += 1;
                let body = self.block(body);
                self.loop_depth -= 1;
                hir::Stmt::While(c, body)
            }
            StmtKind::For(var, iv, body) => {
                let (lo, hi) = (self.expr(&iv.lo), self.expr(&iv.hi));
                for e in [&lo, &hi] {
                    if !matches!(e.set.carrier(), Set::Int | Set::Error) {
                        self.error(
                            e.span,
                            format!("`for` needs `int` endpoints, found `{}`", e.set),
                        );
                    }
                }
                self.scopes.push(HashMap::new());
                let var = self.bind(var, Set::Int, false);
                self.loop_depth += 1;
                let body = self.block(body);
                self.loop_depth -= 1;
                self.scopes.pop();
                hir::Stmt::For(hir::For {
                    var,
                    lo,
                    lo_closed: iv.lo_closed,
                    hi,
                    hi_closed: iv.hi_closed,
                    body,
                })
            }
            StmtKind::Break | StmtKind::Continue => {
                let brk = matches!(s.kind, StmtKind::Break);
                if self.loop_depth == 0 {
                    let kw = if brk { "break" } else { "continue" };
                    self.error(s.span, format!("`{kw}` outside a loop"));
                }
                if brk {
                    hir::Stmt::Break
                } else {
                    hir::Stmt::Continue
                }
            }
            StmtKind::Expr(e) => hir::Stmt::Expr(self.expr(e)),
        })
    }

    fn assign(
        &mut self,
        target: &'a ast::Expr,
        op: Option<BinOp>,
        value: &'a ast::Expr,
        span: Span,
    ) -> Option<hir::Stmt> {
        let mut fields = Vec::new();
        let mut base = target;
        while let E::Field(inner, f) = &base.kind {
            fields.push(f);
            base = inner;
        }
        fields.reverse();
        let E::Name(id) = &base.kind else {
            self.error(
                target.span,
                "can only assign to a variable or a field of one",
            );
            return None;
        };
        let v = match self.lookup_value(id) {
            Value::Var(v) => v,
            Value::None => {
                self.expr(value);
                return None;
            }
            _ => {
                self.error(
                    id.span,
                    format!("can't assign to `{}`: it's not a variable", id.name),
                );
                return None;
            }
        };
        if !self.vars[v].mutable {
            self.error(
                id.span,
                format!(
                    "can't assign to `{}`: it's a `let`; declare it with `var` to change it",
                    id.name
                ),
            );
        }
        let mut set = self.vars[v].set.clone();
        let mut read = mk(H::Var(v), set.clone(), id.span);
        let (mut path, mut rechecks) = (Vec::new(), Vec::new());
        for (k, f) in fields.iter().enumerate() {
            if matches!(set, Set::Predicate(_)) {
                self.record_set_use(&set.clone());
                rechecks.push((k, set.clone()));
            }
            let (i, field_set) = self.field(&set, f);
            if field_set.is_error() {
                self.expr(value);
                return None;
            }
            path.push(i);
            set = field_set;
            let span = read.span.to(f.span);
            read = mk(H::Field(Box::new(read), i), set.clone(), span);
        }
        let mut val = self.expr(value);
        if let Some(op) = op {
            val = self.binary(op, read, val, span);
        }
        let value = self.coerce(val, &set, Failure::Domain);
        Some(hir::Stmt::Assign(hir::Assign {
            var: v,
            path,
            value,
            rechecks,
        }))
    }

    // Patterns

    fn pattern(&mut self, p: &'a ast::Pattern, set: &Set, mode: Mode) -> hir::Pattern {
        let mutable = matches!(mode, Mode::Let { mutable: true });
        let kind = match &p.kind {
            P::Wildcard => PatKind::Wildcard,
            P::Bind(id) => PatKind::Bind(self.bind(id, set.clone(), mutable)),
            P::Constant(id) => {
                self.error(
                    id.span,
                    format!(
                        "unknown enum value `{}`; enumerated sets aren't supported yet",
                        id.name
                    ),
                );
                PatKind::Wildcard
            }
            P::Int(v) => {
                self.literal_pattern(set, &Set::Int, p.span);
                PatKind::Int(*v)
            }
            P::Real(v) => {
                self.literal_pattern(set, &Set::Real, p.span);
                PatKind::Real(*v)
            }
            P::Bool(v) => {
                self.literal_pattern(set, &Set::Bool, p.span);
                PatKind::Bool(*v)
            }
            P::Str(s) => {
                self.literal_pattern(set, &Set::Str, p.span);
                PatKind::Str(s.clone())
            }
            P::Tuple(ps) => {
                let sets = match set.carrier() {
                    Set::Product(sets) if sets.len() == ps.len() => sets.clone(),
                    Set::Error => vec![Set::Error; ps.len()],
                    s => {
                        self.error(
                            p.span,
                            format!("a tuple pattern of {} can't match a `{s}`", ps.len()),
                        );
                        vec![Set::Error; ps.len()]
                    }
                };
                PatKind::Tuple(
                    ps.iter()
                        .zip(&sets)
                        .map(|(p, s)| self.pattern(p, s, mode))
                        .collect(),
                )
            }
            P::Record(name, fields) => return self.record_pattern(p.span, name, fields, set, mode),
            P::Typed(id, s) => {
                let t = self.set_expr(s, None);
                let inner = hir::Pattern {
                    kind: if id.name == "_" {
                        PatKind::Wildcard
                    } else {
                        PatKind::Bind(self.bind(id, t.clone(), mutable))
                    },
                    span: p.span,
                };
                return self.narrow(inner, set, t, p.span);
            }
            P::Or(alts) => {
                let before = self.vars.len();
                let first = self.pattern(&alts[0], set, mode);
                let names: HashMap<String, VarId> = self
                    .scopes
                    .last()
                    .map(|s| {
                        s.iter()
                            .filter(|&(_, &v)| v >= before)
                            .map(|(n, &v)| (n.clone(), v))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut pats = vec![first];
                for alt in &alts[1..] {
                    self.or_binds.push(OrBinds {
                        names: names.clone(),
                        seen: HashSet::new(),
                    });
                    pats.push(self.pattern(alt, set, mode));
                    let ob = self.or_binds.pop().unwrap();
                    for n in names.keys().filter(|n| !ob.seen.contains(*n)) {
                        self.error(
                            alt.span,
                            format!("`{n}` must be bound in every alternative"),
                        );
                    }
                }
                PatKind::Or(pats)
            }
        };
        hir::Pattern { kind, span: p.span }
    }

    fn literal_pattern(&mut self, set: &Set, lit: &Set, span: Span) {
        let c = set.carrier();
        if c != lit && !c.is_error() {
            self.error(
                span,
                format!("this pattern is a `{lit}`, but the value is a `{set}`"),
            );
        }
    }

    /// `inner` matches values of `t`; the scrutinee is a `set`.
    fn narrow(&mut self, inner: hir::Pattern, set: &Set, t: Set, span: Span) -> hir::Pattern {
        if set.subset(&t) {
            return inner;
        }
        if !set.compatible(&t) {
            self.error(span, format!("expected `{t}`, found `{set}`"));
            return inner;
        }
        self.record_set_use(&t);
        hir::Pattern {
            kind: PatKind::In(t, Box::new(inner)),
            span,
        }
    }

    fn record_pattern(
        &mut self,
        span: Span,
        name: &ast::SetName,
        fields: &'a [(Ident, Option<ast::Pattern>)],
        set: &Set,
        mode: Mode,
    ) -> hir::Pattern {
        let mutable = matches!(mode, Mode::Let { mutable: true });
        let t = self.named_set(name);
        let decl = match t.carrier() {
            Set::Record(decl) => decl.clone(),
            other => {
                if !other.is_error() {
                    self.error(name.span(), format!("`{name}` is not a record set"));
                }
                return hir::Pattern {
                    kind: PatKind::Wildcard,
                    span,
                };
            }
        };
        let mut pats: Vec<Option<hir::Pattern>> = vec![None; decl.len()];
        for (n, fp) in fields {
            let Some(i) = decl.iter().position(|(m, _)| m == &n.name) else {
                self.error(n.span, format!("`{name}` has no field `{}`", n.name));
                continue;
            };
            if pats[i].is_some() {
                self.error(n.span, format!("field `{}` appears twice", n.name));
                continue;
            }
            let fset = decl[i].1.clone();
            pats[i] = Some(match fp {
                Some(fp) => self.pattern(fp, &fset, mode),
                None => hir::Pattern {
                    kind: PatKind::Bind(self.bind(n, fset, mutable)),
                    span: n.span,
                },
            });
        }
        let pats = pats
            .into_iter()
            .map(|p| {
                p.unwrap_or(hir::Pattern {
                    kind: PatKind::Wildcard,
                    span,
                })
            })
            .collect();
        let inner = hir::Pattern {
            kind: PatKind::Record(pats),
            span,
        };
        self.narrow(inner, set, t, span)
    }
}
