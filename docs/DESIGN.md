# Fréchet Design Decisions

Rationale for non-obvious choices in the compiler. Language decisions live in
`LANGUAGE.md`; this file covers *how* it's built.

---

## AD on our own IR, not as an LLVM pass

Pipeline: source → AST → set checking → resolved tree → **own IR** → (AD) →
LLVM IR.
Derivatives are generated as new IR functions before lowering.

**Why:** At the IR level we still know the sets (so tangent spaces follow
directly from types), closures, `map`, and in-place updates. After lowering,
LLVM IR only shows `double`, `ptr`, `malloc`, indirect calls and refcount
operations. An LLVM pass would have to rediscover what the compiler already
knew. Prior art: Swift's `@differentiable` on SIL; Dex; JAX's jaxpr.

**Cost:** an extra layer to design and build. Most compilers have one anyway
(Rust MIR, Swift SIL), and it's also where boundary checks and
language-specific optimizations live.

**History:** before Fréchet, AD was tried as a source transform on a small
DSL, then as an LLVM pass over Clang output (Enzyme-style). Both were
dropped: the first for scope, the second because AD APIs in C (marker calls,
attributes, a Clang fork) were unsatisfying, and a pure language with
sets-as-types makes AD cleaner.

---

## Mutation level: value semantics, no references

Mutation is allowed, but never shared (`LANGUAGE.md` A1).

**Why:** Reverse mode's hard problem is memory that is overwritten after it's
read. Without references, every write overwrites exactly one known value, so
the forward sweep saves it without any alias analysis. Rust-style
`&mut` would need a borrow checker plus alias reasoning in AD.

Alternatives considered: local `mut` only (simplest, less expressive);
Rust-style references (most expressive, most complex).

---

## Rust as host language

**Why:** Sum types and pattern matching suit ASTs and IRs. It's already
familiar (noname-lang). Since we only *emit* LLVM IR, the C++-only pass API
is no longer needed.

---

## LLVM via inkwell, linked dynamically

`inkwell` with feature `llvm18-1-prefer-dynamic`.

**Why dynamic:** static linking on Ubuntu requires `libpolly-18-dev` and
links slower. Dynamic linking uses the system `libLLVM.so.18.1`.

---

## Planned: an IR interpreter

**Why:** a reference to check against. If interpreted and compiled results
differ, the bug is in lowering; if both are wrong, it's in AD. It also lets
AD be tested before the LLVM backend exists.

---

## Semantic analysis (phase 2)

- **Sets are a Rust enum mirroring their structure** (`Real`, `Int`,
  `Product`, `Record`, `Function`, `Predicate`, ...), with names resolved.
  Comparing sets compares trees. Interning (sets as integer IDs) can replace
  it later if comparisons get slow.
- **The checker produces a new, resolved tree** in which every node carries
  its set and every name points at its definition. Phase 3 lowers only this
  tree, never the AST. Same idea as rustc's HIR and Swift's typed AST.
- **Subset reasoning is syntactic.** A predicate set is statically a subset
  of itself and of its base set; anything else is a runtime check at the
  boundary. Correct by construction, since boundaries are checked anyway
  (`LANGUAGE.md`, Boundaries). Proving `{ x > 1.0 }` ⊆ `Pos` statically
  (an interval solver) is a later optimization.
- **All errors are collected.** After an error the expression gets an error
  set that is compatible with everything, so one mistake doesn't cascade.
- **Modules** are loaded by `src/modules.rs` in dependency order (root
  last). All files share one span space (`SourceMap`): each file's spans
  start at its own base offset, so a `Span` alone identifies its file and
  the rest of the compiler needs no file IDs.
- **Output: `src/hir.rs`, the input to phase 3.** Every expression has its
  set; names are `VarId`s (unique per binding), `DefId`s or `Builtin`s;
  runtime membership checks are explicit `Check` nodes and conversions
  `Convert` nodes; `f(a, b)` and `x += e` are desugared; all modules are
  merged, with imported functions named `module.name`. `frechet <file>
  --check` prints it, with variables as `name#id`.

---

## Open (compiler)

- IR form: SSA with block arguments (MLIR, SIL) vs ANF (phase 3)
- Memory: refcount + copy-on-write details; runtime in Rust or C (phase 7)
