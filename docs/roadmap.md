# Fréchet Roadmap

`source → AST → set checking → own IR → (AD) → LLVM IR → executable`

---

## Phase 0: Reset ✅
- [x] Rust project, inkwell + LLVM 18 smoke test
- [x] Language spec (`LANGUAGE.md`) with amendments
- [ ] CI runner (#1)

## Phase 1: Frontend (#9) ✅
- [x] Lexer with source locations
- [x] Parser for the core subset
- [x] AST pretty-printer, error reporting

## Phase 2: Semantics (#10)
- [x] `set` is an alias (A10)
- [x] Design: set representation, result storage, error strategy
- [ ] Name resolution
- [ ] Set checking: primitives, predicate sets, products, records, calls
- [ ] Literal typing, `as` casts, implicit subset widening
- [ ] Statements, operators, `let` patterns, `match` exhaustiveness

## Phase 3: Own IR (#11)
- [ ] Decide IR form
- [ ] Lowering AST → IR, IR printer
- [ ] IR interpreter

## Phase 4: LLVM Backend (#12)
- [ ] Scalars, tuples/records as structs
- [ ] Boundary checks → `panic` runtime
- [ ] Recursion with guaranteed tail calls
- [ ] Executable output

## Phase 5: Forward Mode (#13)
- [ ] Derivative operator: syntax + semantics
- [ ] Tangent spaces from sets
- [ ] Finite-difference test harness

## Phase 6: Reverse Mode (#14)
- [ ] Straight-line code
- [ ] Branches
- [ ] Recursion (tape)

## Phase 7: Imperative (value semantics) (#15)
- [ ] `var`, `while`/`for`, in-place update (parsed in phase 1)
- [ ] Refcount + copy-on-write runtime
- [ ] AD saving overwritten values

## Phase 8: Aggregates (#16)
- [ ] Disjoint unions
- [ ] Arrays / lists
- [ ] Closures (closure conversion) and AD through them

## Phase 9: Stretch (#17)
- [ ] Black-Scholes / Monte Carlo Greeks
- [ ] Benchmark vs operator-overloading AAD

---

### Current Status Summary

| Component | Status |
|----------|--------|
| Toolchain + spec | ✅ done |
| Frontend | ✅ done |
| Semantics | 🚧 next |
| IR, backend | ⏳ planned |
| AD | ⏳ planned |
