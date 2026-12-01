# Fréchet Language Reference

> **Status:** initial draft (below), plus the amendments in this section. Where
> they conflict, the amendments win. Fold them into the draft once settled.

## Amendments

### A1. Mutable value semantics (replaces "Immutability")

The commitment *"Immutability. No assignment, no mutation, no implicit shared
state"* becomes:

- **Immutable by default; mutation is opt-in** with `var` (A9).
- **Loops are allowed** alongside recursion.
- **In-place updates** of locally owned values (e.g. `p.x = 1.0`, later
  `v[i] = x`) are allowed. There are no `inout` parameters (A9).
- **No references.** Two names never refer to the same mutable value. Values
  behave as independent copies. The implementation uses reference counting
  plus copy-on-write. Prior art: Hylo (formerly Val), Swift value types.

**Why:** imperative code where it reads better, without aliasing, which keeps
AD tractable (`DESIGN.md`).

### A2. Derivatives are part of the language

Derivatives are a core feature. Tangent spaces are derived from sets:
`T(real) = real`; `T(int)`, `T(bool)`, enums and `string` are `Unit`;
products and records componentwise; a predicate set has the tangent space of
its base (`T(Pos) = real`).

For `f : A -> B`:

```
tangent(f)  : (A, T(A)) -> (B, T(B))    # forward mode: push a direction
adjoint(f)  : (A, T(B)) -> (B, T(A))    # reverse mode: pull a sensitivity
gradient(f) : A -> T(A)                 # f : A -> real; adjoint with seed 1.0
```

```
def f : (real, real) -> real { (x, y) |-> x * sin(y) }

let (y, dy)       = tangent(f)((1.0, 2.0), (1.0, 0.0));   # dy = ∂f/∂x
let (y, (gx, gy)) = adjoint(f)((1.0, 2.0), 1.0);          # the gradient
```

- `tangent`, `adjoint` and `gradient` are reserved names used like calls
  (like `union`). They transform a function at compile time: the argument
  is a `def` name or another `tangent`/`adjoint`/`gradient`, so
  `tangent(adjoint(f))` (forward-over-reverse) works.
- "With respect to" is the seed: `(1.0, 0.0)` gives `∂/∂x`. The compiler
  skips work on constant zero seeds (activity analysis).
- Every operation has a derivative: `int`/`bool` parts carry `unit`,
  comparisons and `as int` have zero tangents, `%` is in A9, domain
  boundaries in A8.
- `Df(x)` as a linear-map value needs closures (phase 8); these forms give
  the same information without them.

### A3. Core subset (v1)

Implemented first:
`real`, `int`, `bool`; predicate sets with boundary checks; products and
records; `def f : A -> B`; `|->`; `let` blocks; `if`/`match`; recursion;
the derivative operator.

Later: closures, disjoint unions, generics, `var`/loops/in-place updates.
Deferred: strings, lists, IO, `validate`, attributes, modules.

### A4. Open questions

None for v1. Settled: derivatives (A2), `-0.0` (A7), mutation, loops and
`%` (A9), `set` as alias (A10), and the file extension: `.fr`.

**Deferred** (designed when their feature arrives; see the draft's Open
Questions):

- Modules and imports, effect tracking with higher-order functions, and
  string interpolation: modules, IO and strings are deferred (A3).
- Functional record update (`Point { ..p, x: 0.0 }`): with `var`,
  `{ var q = p; q.x = 0.0; q }` covers it. Revisit if it gets noisy.

### A5. Functions take one argument

Every function has exactly one domain, so it takes exactly one argument. A
multi-argument call is a call on a product:

- `f(a, b)` is `f((a, b))`. If `p : (real, real)`, then `f(p)` works too.
- `f()` is `f(unit)`, for `f : Unit -> B`.
- `f(a)` is `f` applied to `a` (parentheses alone never make a tuple).

**Why:** it is the mathematical convention (`f : A × B -> C`), and it keeps
AD uniform: the derivative of any function is one linear map
`T(domain) -> T(codomain)`. Codegen may still pass a product as separate
machine arguments. Swift dropped this rule (SE-0110) because of argument
labels, default arguments, overloading and `inout`; Fréchet has none of these
(A9).

### A6. Comparison chains

Comparisons chain as in mathematics: `0.0 <= x < 1.0` means
`0.0 <= x and x < 1.0`, with `x` evaluated once.

- A chain goes one way: only `<`/`<=`, only `>`/`>=`, or only `==`.
- `!=` never chains (`a != b != c` doesn't imply `a != c`).
- Mixed chains such as `a < b > c` are errors; write them with `and`.

**Why:** predicate sets read naturally (`{ x in real : -1.0 <= x <= 1.0 }`),
without C's trap where `a < b < c` compares a bool with a number.

### A7. `real` is the only floating-point type

`float` is removed. `real` is IEEE 754 binary64 that is always finite:

- Every operation that can leave the finite range (overflow in `+ - *`,
  division by zero) is checked and panics with an `ArithmeticError`.
  `1e308 * 10.0` panics instead of giving `inf`. `int` overflow does the same.
- NaN can therefore never occur: it needs an infinity, `0.0 / 0.0`, or an
  out-of-domain call such as `sqrt(-1.0)`, which the domain `Nonneg` rejects.
- Checks that can't fail (e.g. `x * 0.5`) may be removed by the compiler.
- `-0.0` and `0.0` are the same value. The sign could only be seen through
  division by zero, which panics, so it is unobservable (printing shows `0.0`).

With these rules LLVM's `nnan`, `ninf` and `nsz` flags are all sound, so it
may fold `x * 0.0` to `0.0` (see `LLVM.md`).

**Why:** a NaN in a sensitivity silently spreads from far away; here the
error is raised where it happens. `float` can come back for C interop if
needed.

### A8. Derivatives at domain boundaries

For `f : A -> B`, the derivative at `x`:

- checks `x in A`, the same entry check as `f(x)`;
- does not check tangents against `A` or `B`: tangents live in `T(A)` and
  `T(B)` (a tangent of `Pos` may be negative);
- at a boundary point (e.g. `0.0` for `Nonneg`) is the derivative of the code
  as written, usually one-sided. Requiring interior points would need the
  interior of an arbitrary predicate, which isn't computable in general.

A derivative that isn't finite panics with an `ArithmeticError` (A7): the derivative
of `sqrt` at `0.0` is an error, not `inf`.

### A9. Mutation and loops

```
def power : (real, int) -> real {
    (x, n) |-> {
        var acc = 1.0;
        for _ in [0, n) {
            acc *= x;
        }
        acc
    }
}
```

New keywords: `var`, `while`, `for`, `break`, `continue`.

**Bindings.** `var x [: Set] = e;` declares a mutable variable, inside blocks
only. `let` stays immutable.

Both take a pattern that can't fail, binding parts of a value by position or
field: `let (y, dy) = tangent(f)(x, dx);`, `let (y, (gx, gy)) = ...;`,
`let Point { x, y } = p;`. Allowed: names, `_`, `name : Set` (checked like
a typed `let`), and tuples and records of these. Patterns that can fail
(literals, enum values, `or`) need `match`.

**Assignment** is a statement, not an expression: it has no value, and
`if x = y`, `f(x = 1)` and `a = b = 0` are syntax errors.

- `x = e`; `x += e`, `x -= e`, `x *= e`, `x /= e`, `x %= e` mean
  `x = x op e`.
- The target is a `var` followed by zero or more fields: `x`, `p.x`, `a.b.c`
  (list indexes `v[i]` later). Assigning to a `let` is a compile error.
- The new value is checked against the variable's set, like a `let`
  boundary. After `p.x = e`, the field must be in its set and `p` in `p`'s.
- Value semantics: `var q = p; q.x = 9.0;` leaves `p` unchanged
  (copy-on-write).

**Blocks** contain statements: `let`/`var`, assignments, loops,
`break;`/`continue;` and `expr;`. A block may end without a result
expression; its value is then `unit`. Likewise `if` without `else` is
allowed and has the value `unit`.

**Loops.**

- `while cond { ... }`
- `for i in [a, b) { ... }`, over an `int` interval written in maths
  notation: `[a, b]`, `[a, b)`, `(a, b]` or `(a, b)`. An empty interval runs
  zero times. `for` only accepts an interval literal; iterating over other
  values (lists) comes later, and inside a `for` head brackets always mean an
  interval.
- `break;` and `continue;` apply to the innermost loop.
- No `return`: a function body is an expression.

**Remainder** `a % b` is Euclidean, on `int` and `real`: the result is
always in `[0, |b|)`, so `-7 % 3 == 2` (C and Rust give `-1`) and
`-0.1 % 1.0 == 0.9`. It is the mathematical `mod`: `i % n` is a safe
wrap-around index and `angle % (2.0 * pi)` wraps a phase. `a % 0` and
`a % 0.0` panic (A7).

- `real` `%` is computed from `fmod` (exact) plus `|b|` when negative, never
  as `a - b * floor(a / b)` (which loses precision for large `a`).
- Adding `|b|` can round up to `|b|` itself (`-1e-20 % 1.0`); the result is
  then `0.0`, the same point modulo `b`. This keeps the `[0, |b|)` guarantee
  that Rust's `rem_euclid` breaks.
- AD: with `a = q * b + r` and integer `q`, `∂r/∂a = 1` and `∂r/∂b = -q`.
  At the jumps (`a` a multiple of `b`) this is the one-sided derivative (A8).

Intervals may later become general set expressions
(`def f : [0.0, 1.0] -> real`). In set positions `(A, B)` is a product, so
open ends would need ISO notation `]a, b[` there.

**No `inout`.** Under value semantics `inout` would only be sugar for
`v = f(v, k);`, which copy-on-write already updates in place when `v` is
unshared. Functions stay pure, which keeps AD simple.

**AD:** assignments become SSA values in the IR, so AD sees no mutation.
Only loops need a tape; a `while` loop also records its trip count.

### A10. `set` declarations are aliases

`set A := S` names the set `S`; it doesn't create a new type. Two sets are
equal when they have the same values, whatever they're called.

- `set Literal := string` and `set Parameter := string` are both `string`.
  To tell same-shaped values apart, use a tag enum
  (`disjoint_union<RouteTag>(string, string)`) or different record fields.
- Records are structural: `set P2 := record { x: real, y: real }` is the
  same set as `Point`. The name in `Point { x: 1.0, y: 2.0 }` only says which
  set the literal builds.
- An enum value such as `Red` is one value, even if it appears in several
  enumerated sets.
- **Subset widening is implicit:** a `Pos` is a `real`, so it is accepted
  wherever a `real` is expected, without `as`. Narrowing (`x as Pos`) stays
  explicit, and so does `int as real`, which is a conversion, not a subset.

**Why:** it is set theory taken literally, subset checks stay simple, and AD
derives tangent spaces from structure anyway. The cost is no newtype safety
(`Price` and `Rate` as `real` mix freely). An explicit form such as
`set Price := new real` can be added later without breaking programs.

### A11. Parsing decisions made in phase 1

Choices the draft didn't pin down, made while writing the parser:

- `-1` is unary minus applied to `1`; negative literals exist only in patterns.
- `>>` is two adjacent `>` tokens (so `List<List<T>>` works later).
- A `def` body is exactly `{ params |-> expr }`.
- `()` is an error; the unit value is spelled `unit`.
- String literals can't span lines.
- Record literals are also disallowed directly in `match` scrutinees, not just
  `if` conditions (the same ambiguity). The same holds for `while` heads.
- An `if`, `match` or block at the start of a statement ends there, as in
  Rust: `{ if c { ... } (a, b) }` is a statement followed by a tuple, not a
  call. Elsewhere they are ordinary expressions (`1 + if a { 2 } else { 3 }`).

---

# Initial Draft

A small functional language with set-theoretic semantics. Values are
immutable, sets *are* types, and the type of every declaration is its
specification — the compiler generates runtime checks at function
boundaries from those types.

## Character

The language is **strict at boundaries, ergonomic in the middle**.
Predicate-defined sets carve types directly out of mathematical
conditions, and once a value crosses a boundary into a constrained set,
downstream code can trust it without re-validating. The cost of
correctness is paid once, at the edge where data enters.

Six commitments shape every part of the design:

- **Sets as types.** No separate "type" concept; every type is a set.
- **Immutability.** No assignment, no mutation, no implicit shared state.
- **Functions as the only computation.** No statements, no loops.
- **Explicit over implicit.** No implicit conversions; casts are visible
  at the call site.
- **Strict signatures.** A function's type is its full specification.
- **Pure by default.** Side effects are isolated at marked IO boundaries.

## What it's good at

The language fits any task where a value's *type* should express a real
constraint, not just a shape:

- Input validation and data transformation
- Compilers, interpreters, parsers
- Mathematical modeling and formal specifications
- Configuration and DSL processing
- Long-lived data pipelines where correctness matters more than speed

## What it isn't trying to be

- A systems language (no manual memory, no mutation)
- An interactive-UI language (no built-in story for state machines or events)
- A performance-first language (correctness and clarity dominate)

## Overview

```
set Pos := { x in real : x > 0.0 }

def sqrt : Pos -> Pos {
    x |-> some_sqrt_impl(x)
}

let r : Pos = sqrt(2.0 as Pos);
```

Three declarations:

- `set` names a set. Sets *are* types — there is no separate "type" concept.
- `def` defines a function. The signature is a function-type between sets.
- `let` binds a value to a name.

Everything else (expressions, patterns, casts) composes from these.

## Sets

Sets are built from:

- **Primitives**: `int`, `real`, `bool`, `string`, `byte`, `codepoint`.
- **Predicate sets**: `{ x in T : predicate(x) }`. Subset of `T` carved by
  a boolean predicate.
- **Enumerated sets**: `{ Red, Green, Blue }`. Finite set of distinct values.
- **Products**: `(A, B)`, `(A, B, C)`, ... — tuples.
- **Records**: `record { name: A, age: B }` — products with named fields.
- **Disjoint unions**: `disjoint_union(A, B, ...)`. Tagged sum.
- **Function types**: `A -> B`, right-associative.
- **Parameterized sets**: `set Pair<T> := (T, T)`.
- **Stdlib set operations**: `union(A, B)`, `intersect(A, B)`,
  `difference(A, B)`, `powerset(A)`. Reserved names; ordinary function calls.

### Numeric primitives

- `int` — finite-width integers.
- `real` — finite floating-point. Excludes `NaN` and `±inf`. **The only
  type for fractional numbers** (A7). Not the mathematical reals.

### Unit and Empty

- `Unit` — set with exactly one value, spelled `unit`. The natural
  payload type for variants and return positions that need a value but
  carry no data.
- `Empty` — set with zero values. No `Empty` value can be constructed.
  A function returning `Empty` cannot terminate normally.

`disjoint_union(T, Unit)` is the "maybe absent" shape: either a `T` or the
single value `unit`. Don't use `Empty` for this. `disjoint_union(T, Empty)`
has an uninhabitable second variant, so it is just `T`.

### Strings

`string` is a UTF-8 byte sequence, opaque. No indexing, no `length(s)`.
Three explicit view functions:

- `bytes(s) : List<byte>`
- `codepoints(s) : List<codepoint>`
- `graphemes(s) : List<string>`

Anything requiring "what is a character" goes through a view. Equality,
concatenation, and string literals work on bare `string`.

Constrained strings via predicate sets:

```
set Username := { s in string : length(bytes(s)) <= 32 }
set Ascii    := { s in string : all_ascii(bytes(s)) }
```

## Records

A record is a product with named fields.

```
set Point := record { x: real, y: real }

set Ord<T> := record {
    eq   : Eq<T>,
    less : (T, T) -> bool,
}
```

Construction names the record, and every field must be given:

```
let p = Point { x: 1.0, y: 2.0 };
let int_ord = Ord<int> { eq: int_eq, less: (a, b) |-> a < b };
```

Fields are read with `.`:

```
let norm_squared = p.x * p.x + p.y * p.y;
let smaller = int_ord.less(3, 5);
```

Records are immutable like every other value. There are no methods: `.`
only reads a field, and a field holding a function is called like any
other function value.

Patterns destructure by field name. A bare field name binds the field to a
variable of the same name:

```
match p {
    Point { x: 0.0, y } => ...,      # on the y-axis
    Point { x, y }      => ...,
}
```

Equality is fieldwise. It's defined when every field has equality, so not
for records that hold functions.

Parsing rule: a record literal can't appear directly as the condition of
`if` or the scrutinee of `match`, because `if q == Point { ... }` is
ambiguous with the block that follows. Wrap it in parentheses.

## IO

The language has no built-in IO primitives. All IO — printing, reading,
file access, networking — lives in the stdlib. IO functions follow three
conventions:

1. **Marked with `[io]`** — a reserved attribute identifying the function
   as having an IO effect. Today this is documentation; in the planned
   effect-tracking extension it propagates up the call graph so callers
   of IO functions must also be `[io]`.

2. **Return `disjoint_union(Good, IOError)`** — IO can fail (broken
   pipe, file not found, network timeout) and failure is data, not a
   panic. `Good` is typically `Unit` for operations whose success
   conveys no data (`print`), or the produced value for operations that
   read (`read_line` returns `string`).

3. **Sequenced by evaluation order** — `let _ = print("a"); let _ =
   print("b");` runs in textual order. No monad, no special syntax;
   the runtime respects the block's top-to-bottom flow.

Example stdlib signatures:

```
[io] def print     : string -> disjoint_union(Unit, IOError)
[io] def println   : string -> disjoint_union(Unit, IOError)
[io] def read_line : Unit   -> disjoint_union(string, IOError)
[io] def read_file : Path   -> disjoint_union(string, IOError)
```

Call site, ignoring failure:

```
let _ = print("hello");
```

Call site, handling failure:

```
match print("hello") {
    _ : Unit    => ...,
    e : IOError => ...,
}
```

Pure functions (no `[io]`) are guaranteed by their signature not to do
IO. This is a real boundary the language enforces (in the planned
effect-tracking system) — pure code cannot accidentally print, write
files, or call the network.

## Boundaries

Every `:` (annotation, parameter, return) asserts set membership at runtime.

- **Function entry** — checks each argument is in its declared domain.
  Failure raises `DomainError`.
- **Function exit** — checks the result is in the declared codomain.
  Failure raises `RangeError`.
- **`let` binding** — checks the bound value is in the annotated set.

```
def half : Pos -> Pos {
    x |-> x * 0.5
}

half(3.0 as Pos)       # ok, 3.0 > 0
half(-1.0 as Pos)      # panics at the cast: -1.0 is not in Pos
```

### Two patterns: internal vs IO

The same predicate set plays two different roles depending on where it
appears. The function's signature picks which role.

**Internal-boundary pattern.** The function takes a predicate set directly
as a parameter. The signature says: *the caller has already produced a
valid value of this set*. Inside the function, the value is trusted —
no validation, no `match`, no error handling.

```
def half : Pos -> Pos {
    x |-> x * 0.5
}
```

If a caller passes garbage (e.g., a negative real cast to `Pos`), the
boundary check fires and the program **panics** (aborts immediately, not
catchable). This is intentional: receiving a value outside the declared
domain means the calling code has a bug, and there is no meaningful
recovery — `half(-3.0)` has no correct answer. The panic gives a stack
trace pointing at the broken invariant, the programmer fixes the bug.

**IO-boundary pattern.** The function takes a raw type (`string`, `bytes`,
etc.) and *checks* whether it fits a constrained set. Bad input is part
of the contract; failure is expected and recoverable. These functions
return `disjoint_union(Good, Error)` instead of panicking.

```
def parse_positive : string -> disjoint_union(Pos, ParseError) {
    s |-> ...     # implementation either succeeds or returns an error
}
```

The caller `match`es the result and handles each case. No panic.

### Why the split exists

The two patterns avoid two problems at once:

- *Without* the internal-boundary pattern: every function would have to
  validate its arguments and return errors, even when the caller has
  *just* established the value is valid. Every call site becomes a
  `match` cascade. The validation is repeated at every level.
- *Without* the IO-boundary pattern: every program would panic on the
  first piece of bad user input. Real software has to handle bad input
  gracefully — that's the whole *point* of an IO boundary.

By splitting, validation happens **once**, at the IO boundary, where it
belongs. After that, the validated value (`Pos`, `Username`, etc.) flows
through internal functions that trust the type and do their work.

### Choosing which pattern

| Use internal-boundary when... | Use IO-boundary when... |
|---|---|
| Caller controls the value (just computed it) | Value comes from the outside world (user input, file, network, parse) |
| Failure means a bug in *your* code | Failure means bad input, an expected event |
| You want the type system to enforce the invariant downstream | You want to gather errors and report them to the user |

Functions are layered: the IO function validates and produces clean
values; internal functions consume them.

```
# IO layer — validates raw strings, returns Good or Error
def signup_from_input : (string, string, string)
                     -> disjoint_union(User, SignupErrors)
{
    (u, e, p) |-> { ... }
}

# Internal layer — trusts its inputs
def create_user : (Username, Email, Password) -> User {
    (u, e, p) |-> (u, e, p)
}
```

## Functions

```
def add : (int, int) -> int {
    (a, b) |-> a + b
}
```

- Multi-argument functions take a **product domain**, not curried arrows.
- `->` is the type arrow; `|->` is the value-level "maps to" in the body.
- **Functions are first-class values.** A `def`-bound name can be assigned,
  passed, returned, stored.
- **No free partial application.** Use a lambda: `x |-> f(a, x)`.
- Currying is allowed (`A -> B -> C`) but not the default form.
- **Tail-call optimization is guaranteed.** Recursion is the looping
  construct; there are no loops.

### Function bodies

A body is a brace-delimited block: zero or more `let` declarations,
followed by an expression whose value is the block's value.

```
{ let x = compute(); let y = double(x); x + y }
```

For a body that's just one expression:

```
{ x * x }
```

The block has no `return` keyword and no early exit. There are no
statements separate from expressions — the last expression *is* the
value.

### Lambdas

```
let inc = x |-> x + 1;
let sum = (a, b) |-> a + b;
let make_adder = x |-> y |-> x + y;
```

A lambda's parameter is a name, a tuple of names, or a typed name.

### Where clauses

Auxiliary sets defined alongside a function signature:

```
def quantize : Sample -> Bucket
where
    Sample := { x in real : -1.0 <= x <= 1.0 },
    Bucket := { b in int : 0 <= b < 256 }
{
    x |-> int_floor((x + 1.0) * 128.0)
}
```

`where` is a clause, not a block. Names defined there are in scope for
both the signature and the body. Type parameters stay at the function
head, not in `where`.

## Casts

One cast operator: `expr as T`. It asserts that the value is in `T`, and
its result type is always `T`.

- **Widening** (`int as real`, `Pos as real`): always
  succeeds.
- **Narrowing** (`real as int`, `real as Pos`): succeeds
  if the value is in `T`, otherwise **panics** with a `DomainError`. A
  failed narrowing cast is a bug at the call site, the same as a failed
  entry check.

When failure is an expected outcome rather than a bug, use `validate`,
which returns the failure as a value (see Validate).

```
let r : real = n as real;            # widening
let p : Pos  = x as Pos;             # narrowing; panics if x <= 0.0
let checked  = validate x in Pos;    # disjoint_union(Pos, DomainError)
```

Numeric narrowing checks membership, not rounding: `3.5 as int` panics
because 3.5 is not an integer. Round explicitly first (`floor`, `round`).

## Numeric literals

Literal shape determines type:

- No decimal point → `int`. (`5`, `0`, `-17`)
- With decimal point → `real`. (`5.0`, `3.14`, `-2.5e10`)

No literal polymorphism. `let r : real = 5` is a compile error; write
`5.0`. No implicit conversions; mixing `int` and `real` requires `as`.

## Equality

`==` and `!=` are primitive operators of type `(T, T) -> bool`.

Defined for: primitives, enums, products, predicate sets, disjoint unions.

Not defined for: function sets, infinite or predicate-defined set values
(use case-by-case decision functions).

Equality is **intra-set only** — operands must be in the same set. Cross-set
equality requires lifting via `as`:

```
(x : Pos) == (y : real)        # compile error
x as real == y                  # ok
```

## Validate

`validate expr in S` checks whether `expr` is in `S`, structurally, and
returns the result as a value. Unlike `as` (which panics on failure) or
`in` (which returns a `bool`), `validate` gives back *either* the value
typed as `S` *or* a list of every per-component `DomainError` that
prevented membership.

```
let outcome = validate s in Username;
# outcome : disjoint_union(Username, DomainError)
```

For a product set, validation descends component-wise and gathers errors
from every position:

```
let outcome = validate (u, e, p) in (Username, Email, Password);
# outcome : disjoint_union((Username, Email, Password), List<DomainError>)
```

Each `DomainError` carries the position, the offending value, and the
expected set, so callers can format error messages or route them per
field.

```
def signup_from_input : (string, string, string)
                     -> disjoint_union(User, List<DomainError>)
{
    triple |-> match validate triple in (Username, Email, Password) {
        validated : (Username, Email, Password) => create_user(validated),
        errors    : List<DomainError>           => errors,
    }
}
```

`validate` is the third member of the membership-check family:

| Operator | Question | Returns | On failure |
|---|---|---|---|
| `expr in S` | Is it in S? | `bool` | — |
| `expr as S` | Assert it's in S | `S` | panics |
| `validate expr in S` | Check structurally | `disjoint_union(S, DomainError)` (single) / `disjoint_union(S, List<DomainError>)` (product) | propagates as data, never panics |

Use `validate` at IO boundaries where bad input is expected and you want
to gather all errors at once. Use `as` at internal-trust boundaries where
the value should be valid and failure is a bug.

## Pattern matching

```
match expr {
    pattern => value,
    pattern when condition => value,
    ...
}
```

`match` is an expression, exhaustively checked at compile time. Arms are
comma-separated; trailing comma allowed.

### Patterns

- **Literals**: `0`, `"hello"`, `true`.
- **Wildcard**: `_` matches anything without binding.
- **Names**: bind the matched value.
- **Tuples**: `(a, b)`, `(a, _, c)`, nested.
- **Records**: `Point { x, y: 0.0 }`.
- **Typed**: `name : Type` (for disjoint-union variants).
- **Or-patterns**: `1 or 2 or 3`. All alternatives must bind the same names.
- **Guards**: `pattern when condition` filters with a boolean expression.

Capitalization decides what a name in a pattern does. A capitalized name
must refer to an existing enum value and matches by equality. A lowercase
name always binds. In `(First, n)`, `First` matches and `n` binds. A
capitalized name that doesn't resolve is a compile error.

### Matching disjoint unions

Two forms, picked by the compiler based on whether variant types are
distinct:

**Distinct types — match by type.**

```
set Result := disjoint_union(int, string)

match r {
    n : int    => "got int",
    s : string => "got string",
}
```

**Duplicate types — tag enum required.**

```
set BinaryTag := { First, Second }
set IntPair := disjoint_union<BinaryTag>(int, int)

match p {
    (First, n)  => "first int",
    (Second, n) => "second int",
}
```

### Recursive disjoint unions

Recursive types nearly always need a tag enum. Once a variant has a type
that contains (or is) the parent set, type-based discrimination breaks
down — a value of an inner type could match multiple variants. The tag
enum disambiguates explicitly.

```
set BinaryOp := { Add, Sub, Mul, Div }
set ExprTag := { Literal, Binary, Negation }
set Expr := disjoint_union<ExprTag>(
    real,
    (BinaryOp, Expr, Expr),
    Expr,
)
```

### Constructor helpers

Building values of a recursive disjoint_union directly requires writing
`as <Set>` for every sub-expression, which gets noisy quickly. The
convention is to define one **constructor helper** per variant:

```
def lit : real                    -> Expr { x |-> (Literal, x) as Expr }
def bin : (BinaryOp, Expr, Expr)  -> Expr { t |-> (Binary,  t) as Expr }
def neg : Expr                    -> Expr { e |-> (Negation, e) as Expr }
```

With these, building values reads cleanly:

```
# (3 + 4) * -2
let example = bin((Mul,
    bin((Add, lit(3.0), lit(4.0))),
    neg(lit(2.0)),
));
```

This is convention, not a language feature — the constructors are
ordinary functions written once per variant, and used everywhere the
recursive type is constructed.

## If / else

```
if condition { value } else { value }
```

Both branches are blocks; the whole form is an expression. This is sugar
for `match condition { true => ..., false => ... }`.

`else if` chains are supported:

```
if a { x } else if b { y } else if c { z } else { w }
```

This is sugar for `if a { x } else { if b { y } else { if c { z } else { w } } }`.

## Lists

`List<T>` is a stdlib type: a **persistent dynamic array** with structural
sharing. Immutable; updates return new lists sharing most of the structure
with the original. Performance is roughly O(log n) for random access,
append, prepend, and update — fast enough in practice that users
generally don't think about it.

```
let xs : List<int> = [1, 2, 3];           # literal syntax
let doubled = map(xs, x |-> x * 2);
let first = head(xs);                      # disjoint_union(int, Unit)
let rest = tail(xs);                       # disjoint_union(List<int>, Unit)
let four = index(xs, 0);                   # disjoint_union(int, OutOfRange)
```

The `[a, b, c]` literal desugars to constructor calls on `List<T>`.

`List<T>` is **opaque** — you don't pattern-match on its variants. Instead,
the stdlib provides:

- Inspection: `length`, `is_empty`, `head`, `tail`, `index`
- Transformation: `map`, `filter`, `fold`, `reverse`, `concat`, `append`,
  `prepend`
- Search: `find`, `contains`, `position`
- Conversion: `to_string` for printable elements

If a user wants a Lisp-style linked list with pattern matching on
`Cons`/`Empty`, they can define their own recursive type using
`disjoint_union`. The stdlib doesn't ship one — `List<T>` is for everyday
use, and a linked list pattern is for the rare case where recursion-on-shape
is the right idiom.

## Attributes

Metadata on `set` and `def` declarations, written before the declaration:

```
[deprecated]
set OldName := ...

[experimental, internal]
def helper : ... { ... }
```

Attributes are reserved bare identifiers; the language defines which are
recognized: `io`, `deprecated`, `experimental`, `internal`. User-defined
attributes are not supported.

## Generics and structured sets

Type parameters are written `<T>`. There are no traits or typeclasses.
When a generic function needs operations on `T`, it takes a **structured
set**: a record of those operations. This is the mathematical notion of a
set equipped with structure. A poset is a set with an order; a monoid is a
set with an operation and an identity.

The stdlib defines the common structures:

```
set Eq<T>     := record { eq: (T, T) -> bool }
set Ord<T>    := record { eq: Eq<T>, less: (T, T) -> bool }
set Monoid<T> := record { op: (T, T) -> T, identity: T }
set Group<T>  := record { monoid: Monoid<T>, inverse: T -> T }
set Ring<T>   := record { add: Group<T>, mul: Monoid<T> }
```

The structure is passed explicitly:

```
def sort<T> : (List<T>, Ord<T>) -> List<T> { ... }

let sorted = sort(numbers, int_ord);
```

One set can carry several structures. `(int, +, 0)` and `(int, *, 1)` are
both monoids. That's why the structure is a value you choose, not a
property of the type. Laws (associativity, identity, ...) are documented on
each structure, not checked.

### Canonical instances

The canonical instance for a type and structure is named
`<type>_<structure>`. The stdlib ships them for primitives: `int_eq`,
`int_ord`, `real_ord`, `string_eq`, `string_ord`, `int_ring`, and so on.

There is at most one canonical instance per (type, structure). Where there
is no single natural choice, there is no canonical instance. `int` has two
natural monoids, so the stdlib names them `int_add_monoid` and
`int_mul_monoid`, and neither is `int_monoid`.

User types follow the same convention. Other instances are ordinary values
with descriptive names:

```
set Priority := { Low, Medium, High }

let priority_eq  = Eq<Priority>  { eq: (a, b) |-> a == b };
let priority_ord = Ord<Priority> {
    eq:   priority_eq,
    less: (a, b) |-> rank(a) < rank(b),
};

let by_age = Ord<User> { ... };          # not canonical, just a value
```

### Planned: bounded generics

A later version adds bounds, so the structure is found instead of passed:

```
def sort<T : Ord> : List<T> -> List<T> { ... }

let sorted = sort(numbers);              # finds int_ord
```

The resolution rule is fixed now, so adding it later doesn't change the
meaning of existing code:

- The compiler looks up the canonical instance for (type, structure) by
  its conventional name.
- Two candidates in scope is a compile error.
- No candidate means the caller passes one explicitly.
- Nothing beyond that: no search, no overlap resolution, no implicit
  conversions.

Passing an instance explicitly stays valid, so `sort(users, by_age)` works
before and after.

## Operators

### Symbols (raw-value operations)

- Arithmetic: `+ - * / %`
- Comparison: `== != < <= > >=`
- Bitwise: `& | ^ ~`
- Shifts: `<< >>`

### Keywords (everything else)

- Boolean: `and`, `or`, `not`
- Set: `in`, `subset of`
- Cast: `as`
- Validation: `validate ... in ...`
- Records: `record`
- Control: `match`, `when`, `if`/`else`

### Operator precedence (lowest to highest)

```
or
and
not             (prefix)
==  !=  <  <=  >  >=
in
subset of
|
^
&
<<              (shift left)
>>              (shift right; two adjacent `>` tokens)
+  -
*  /  %
-               (unary)
~               (prefix)
as              (postfix cast)
call, field     (postfix: expr(args), expr.field)
```

## Lexical

- **Source**: ASCII. Some editors render ligatures (`->` as `→`, `!=` as `≠`),
  but source text is ASCII.
- **Comments**: `#` to end of line.
- **Whitespace**: insignificant (no indentation rules).
- **Identifiers**: `[a-zA-Z_][a-zA-Z_0-9]*`. Reserved keywords cannot be
  shadowed; reserved stdlib names (`Unit`, `Empty`, `unit`, `union`,
  `intersect`, `difference`, `powerset`, and the canonical instances)
  cannot either.
- **Naming**: one fixed style. Sets and enum values are `CamelCase`;
  functions, bindings and record fields are `snake_case`. The compiler
  warns on violations. Pattern matching depends on the capitalization.
- **String literals**: `"..."` with escapes `\n \r \t \" \\ \0 \uXXXX`.
- **Integer literals**: `[0-9]+`. No separators.
- **Real literals**: `[0-9]+.[0-9]+` optionally with `e[+-]?[0-9]+`, or
  `[0-9]+e[+-]?[0-9]+`.

## What the language deliberately omits

- Loops (use recursion + tail calls).
- Mutation, assignment, `var`/`mut`.
- Inheritance, interfaces, traits, typeclasses. Structured sets cover
  the same need (see Generics).
- Null, `Option`-as-language-feature (use `disjoint_union(T, Unit)`).
- Implicit conversions of any kind.
- Methods. Records have fields; `.` only reads them.
- Early returns from functions.
- Macros, reflection.
- Statements separate from expressions.

## Open questions

- **Modules and imports.** Deferred (A4). Every example assumes one flat
  namespace.
- ~~**Is a `set` declaration an alias or a new type?**~~ An alias (A10);
  `route_matcher.lang` needs a tag enum.
- **Effect tracking and higher-order functions.** Once `[io]` is
  enforced, `map` either comes in pure and `[io]` versions or needs effect
  polymorphism. The current lean is two versions. Deferred (A4).
- **String interpolation.** Nested `concat` calls are painful
  (`json.lang`). No syntax chosen. Deferred (A4).
- **Functional record update** (`Point { ..p, x: 0.0 }`). Deferred (A4):
  `var` covers it for now.
