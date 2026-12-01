# Fréchet Glossary

---

## Automatic Differentiation

| Term | Meaning |
|---|---|
| **AD** | Computing exact derivatives of a program by applying the chain rule to each operation. It's not symbolic algebra and not finite differences. |
| **AAD** | *Adjoint* AD, i.e. reverse mode. The name is common in quant finance. |
| **Forward mode** | Propagates derivatives *with* the computation, from inputs to outputs. One pass gives the derivative along one input direction. |
| **Reverse mode** | Runs the computation, then propagates sensitivities *backwards* from the output. One reverse pass gives the derivative with respect to every input. |
| **Tangent** (`ẋ`) | In forward mode, the derivative of a value with respect to the chosen input direction. |
| **Adjoint** (`x̄`) | In reverse mode, the derivative of the *output* with respect to a value. |
| **Seed** | The starting derivative. In forward mode it's the input tangents (a direction); in reverse mode it's the output adjoint (usually 1). |
| **Dual number** | A value paired with its tangent, `(v, v̇)`. Forward mode can be seen as evaluating on dual numbers. |
| **Forward sweep** | The first half of reverse mode: compute and keep whatever the backward pass needs. |
| **Reverse sweep** | The second half: visit operations in reverse order and accumulate adjoints. |
| **Tape** | The storage of intermediate values (or operations) recorded in the forward sweep. |
| **Checkpointing** | Storing only some intermediates and recomputing the rest, trading time for memory. |
| **Activity** | A value is *active* if it depends on the inputs and affects the output. Only active values need derivatives. |
| **Source transformation** | AD done by generating new code (this project), as opposed to *operator overloading* (a runtime library that records a tape). |
| **Jacobian** | The matrix of all partial derivatives. Forward mode gives one column per pass, reverse mode one row per pass. |

---

## Compiler / LLVM

| Term | Meaning |
|---|---|
| **AST** | Abstract syntax tree, the parser's output. |
| **Name resolution** | Working out which definition each name refers to (a variable, function, set or built-in), following scopes and shadowing. |
| **Resolved tree** (HIR) | Semantic analysis's output (`src/hir.rs`): the program with every name resolved and every expression's set known. The input to the own IR. |
| **Exhaustiveness** | A `match` covers every possible value. Checked at compile time with the *usefulness* algorithm, which also finds unreachable arms. |
| **LLVM IR** | LLVM's typed, assembly-like intermediate language (`.ll`). |
| **SSA** | Static single assignment: every value is defined exactly once. |
| **Basic block** | A straight-line sequence of instructions ending in a terminator (branch or return). |
| **Phi node** | An SSA instruction that picks a value depending on which predecessor block was taken. |
| **`alloca`** | A stack slot. Frontends put variables here; `mem2reg` promotes them to SSA. |
| **Intrinsic** | A built-in LLVM function such as `llvm.sin.f64` that the optimizer understands. |
| **Pass pipeline** | The sequence of optimization passes; `-O2` is the default module pipeline. |

---

## Fréchet

| Term | Meaning |
|---|---|
| **Fréchet derivative** | The derivative of a map between normed spaces, as a linear map. The derivative of `f : A -> B` at a point is a linear map `T(A) -> T(B)`. |
| **Tangent space** `T(S)` | The set of directions a value of `S` can move in. `T(real) = real`, `T(int) = Unit`, componentwise for products and records. |
| **Predicate set** | `{ x in S : p(x) }`: the values of `S` satisfying `p`. A subset of `S`. |
| **Widening** | Using a value where a larger set is expected (`Pos` as `real`). Always implicit, never checked. |
| **Narrowing** | Using a value where a smaller set is expected (`real` as `Pos`). Implicit at boundaries, explicit with `as`; checked at runtime. |
| **Boundary check** | Runtime check that a value is in its declared set: function arguments and results, typed `let`/`var`, assignments, and `as`. A `Check` node in the resolved tree. |
| **Module** | One `.fr` file. `import a.b;` loads `a/b.fr`; its names are then *qualified*: `b.name`. |
| **Qualified name** | A name with its module in front, `stats.ncdf`. `import stats.{ncdf}` also allows plain `ncdf`. |
| **Prelude** | Sets and functions always in scope: `Pos`, `Nonneg`, `Nat`, `sqrt`, `exp`, ... (`LANGUAGE.md` A12). |
| **Own IR** | Fréchet's typed intermediate representation between the AST and LLVM IR, where AD runs. |
| **Value semantics** | Every value behaves as an independent copy; no two names share mutable state. |
| **Copy-on-write** | Values are shared until one copy is modified, then copied. Makes value semantics cheap. |
| **Closure conversion** | Lowering lambdas to a function pointer plus a struct holding the captured variables. |
| **ANF** | A-normal form: every intermediate value is named by a `let`. |
| **Block arguments** | SSA without phi nodes: blocks take parameters (MLIR, Swift SIL). |
