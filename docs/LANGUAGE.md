# Fréchet Language Reference

A small language where sets are types and derivatives are part of the
language. Functional at heart, with value-semantics mutation where it reads
better. The type of every declaration is its specification: the compiler
checks what it can and generates runtime checks at boundaries for the rest.

> **Status.** This is the v1 language. Sections marked **(planned)** are
> designed but not implemented yet. The [decision log](#decision-log) records
> why each choice was made (A1–A15; code and docs cite these numbers).

## Character

The language is **strict at boundaries, ergonomic in the middle**.
Predicate-defined sets carve types directly out of mathematical
conditions, and once a value crosses a boundary into a constrained set,
downstream code can trust it without re-validating. The cost of
correctness is paid once, at the edge where data enters.

Seven commitments shape every part of the design:

- **Sets as types.** No separate "type" concept; every type is a set.
- **Value semantics.** Immutable by default; mutation is opt-in with `var`,
  and two names never share a mutable value. No references.
- **Expressions first.** Functions and expressions do the work; statements
  and loops are there where they read better.
- **Explicit over implicit.** No implicit conversions; checks happen at
  visible boundaries.
- **Strict signatures.** A function's type is its full specification.
- **Pure by default.** Only `main` does IO.
- **Derivatives built in.** Every function can be differentiated, forward
  or reverse, with tangent spaces derived from its sets.

## What it's good at

The language fits any task where a value's *type* should express a real
constraint, not just a shape:

- Numerical code that needs exact derivatives: quantitative finance (AAD),
  optimization, scientific computing
- Mathematical modeling and formal specifications
- Input validation and data transformation
- Compilers, interpreters, parsers
- Long-lived data pipelines where correctness matters more than speed

## What it isn't trying to be

- A systems language (no manual memory, no references)
- An interactive-UI language (no built-in story for state machines or events)
- A performance-first language (correctness and clarity dominate)

## Overview

```
set Pos := { x in real : x > 0.0 }

def half : Pos -> Pos {
    x |-> x * 0.5
}

def main : Unit -> Unit {
    _ |-> print(half(3.0), gradient(half)(3.0))
}
```

Four declarations:

- `set` names a set. Sets *are* types; there is no separate "type" concept.
- `def` defines a function. The signature is a function set between sets.
- `let` binds a value to a name.
- `import` brings in another file.

Everything else (expressions, patterns, casts) composes from these.

---

## Programs and modules

### Files and imports

One file is one module; the extension is `.fr`. Paths are relative to the
importing file.

```
import stats;                    # stats.fr, next to this file
import finance.options;          # finance/options.fr
import stats.{ncdf, Prob};       # also unqualified

let p = stats.ncdf(x);           # qualified by the last path segment
def f : real -> options.Market { ... }
let m = options.Market { spot: 100.0, rate: 0.05 };
```

- **Qualified by default.** `import a.b;` makes `b.name` refer to `name` in
  `a/b.fr`. `import a.b.{x, Y};` makes `x` and `Y` usable without the
  prefix too, and only those. Nothing enters a scope unannounced, so adding
  a function to a module never breaks a file that imports it.
- A module exposes its own top-level `set`s, `def`s and `let`s, not what it
  imports. Everything is public.
- An unqualified import that clashes with one of the file's own
  declarations is an error.
- Import cycles are errors.

### Running a program

A program runs by evaluating every top-level `let`, then calling `main`:

```
def main : Unit -> Unit {
    _ |-> {
        let s = read_real();
        print(bs_call(s, 100.0, 0.05, 0.2, 1.0));
    }
}
```

- `main` is a `Unit -> Unit` in the file being run. A file without `main` is
  a library; an imported file's `main` is ignored, so a library can carry a
  `main` for trying it out.
- Returning from `main` exits with status 0; a panic exits with status 1.
- `main` can't be called or used as a value.

### Top-level order

- `set` and `def` can be used before they're declared, so functions can be
  mutually recursive.
- Top-level `let`s are **pure constants**. They run in order, before
  `main`; each may only use earlier ones, also through the functions it
  calls and the sets it checks. Modules initialize in dependency order: a
  module's `let`s run after those of the modules it imports. The compiler
  rejects any use before initialization.

### Prelude

Always in scope, unqualified. A top-level declaration of the same name
shadows it.

```
set Pos    := { x in real : x > 0.0 }
set Nonneg := { x in real : x >= 0.0 }
set Nat    := { n in int : n >= 0 }

sqrt : Nonneg -> Nonneg      log : Pos -> real       exp : real -> Nonneg
sin, cos, erf : real -> real                         abs : real -> Nonneg
floor, ceil, round : real -> real
print, read_real, read_int, read_line              # IO, `main` only
```

- `exp` returns `Nonneg`, not `Pos`: `exp(-800.0)` underflows to `0.0`.
- Convert with `floor(x) as int`; `as int` checks that the value is whole.
- These functions are the primitives that derivatives are built from.
- Reserved, and never shadowable: `unit`, `tangent`, `adjoint`, `gradient`,
  and the primitive sets.

---

## Sets

Sets are built from:

- **Primitives**: `int`, `real`, `bool`, `string`, `Unit`, `Empty`.
  `byte` and `codepoint` are **(planned)** with string views.
- **Predicate sets**: `{ x in T : predicate(x) }`. Subset of `T` carved by
  a boolean predicate.
- **Products**: `(A, B)`, `(A, B, C)`, ... (tuples).
- **Records**: `record { name: A, age: B }`, products with named fields.
- **Function sets**: `A -> B`, right-associative.
- **Enumerated sets** **(planned)**: `{ Red, Green, Blue }`. Finite set of
  distinct values.
- **Disjoint unions** **(planned)**: `disjoint_union(A, B, ...)`. Tagged sum.
- **Parameterized sets** **(planned)**: `set Pair<T> := (T, T)`.
- **Stdlib set operations** **(planned)**: `union(A, B)`, `intersect(A, B)`,
  `difference(A, B)`, `powerset(A)`. Reserved names; ordinary function calls.

### `set` declarations are aliases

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

### Predicate sets

A predicate may use its own variable, functions, and top-level constants,
including later ones:

```
let size = 256;
set Bucket := { b in int : 0 <= b < size }
```

A check against `Bucket` reads `size`, so it can't run before `size` exists;
the compiler checks this. Sets that depend on input or on a function's
argument are dependent sets, **(planned)** in #21.

### Subsets

- **Widening is implicit and free:** a `Pos` is a `real`, so it is accepted
  wherever a `real` is expected.
- **Narrowing at a boundary is implicit, with a runtime check** (see
  Boundaries).
- `int` is not a subset of `real`: `int as real` is an explicit conversion.

The compiler's subset reasoning is syntactic: a predicate set is a subset
of itself and of its base. `{ x in real : x > 1.0 }` into `Pos` is checked
at runtime.

### Numeric primitives

- `int`: a 64-bit signed integer. Overflow panics (see Arithmetic).
- `real`: IEEE 754 binary64 that is **always finite**. It excludes `NaN`
  and `±inf`, and is the only type for fractional numbers. Not the
  mathematical reals.

### Unit and Empty

- `Unit`: the set with exactly one value, spelled `unit`. The natural
  payload type for variants and return positions that need a value but
  carry no data.
- `Empty`: the set with zero values. No `Empty` value can be constructed.
  A function returning `Empty` cannot terminate normally.

`disjoint_union(T, Unit)` is the "maybe absent" shape: either a `T` or the
single value `unit`. Don't use `Empty` for this. `disjoint_union(T, Empty)`
has an uninhabitable second variant, so it is just `T`.

### Strings

String literals, equality and `print` work today. The rest is
**(planned)**:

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

---

## Records

A record is a product with named fields.

```
set Point := record { x: real, y: real }
```

Construction names the record, and every field must be given:

```
let p = Point { x: 1.0, y: 2.0 };
```

Fields are read with `.`:

```
let norm_squared = p.x * p.x + p.y * p.y;
```

There are no methods: `.` only reads a field, and a field holding a
function is called like any other function value. A field of a `var` can be
assigned (see Bindings and mutation).

Patterns destructure by field name. A bare field name binds the field to a
variable of the same name; unmentioned fields are ignored:

```
match p {
    Point { x: 0.0, y: _ } => ...,      # on the y-axis
    Point { x, y }         => ...,
}
```

Equality is fieldwise. It's defined when every field has equality, so not
for records that hold functions.

---

## Functions

```
def add : (int, int) -> int {
    (a, b) |-> a + b
}
```

- `->` is the set arrow; `|->` is the value-level "maps to" in the body.
- A `def` body is exactly `{ params |-> expr }`.
- **Functions take one argument.** A multi-argument function has a product
  domain: `f(a, b)` is `f((a, b))`, and if `p : (int, int)` then `f(p)`
  works too. `f()` is `f(unit)`. Parentheses alone never make a tuple:
  `f(a)` is `f` applied to `a`.
- **Functions are values.** A `def` name can be passed and stored.
- Currying is allowed (`A -> B -> C`) but not the default form.
- **Tail-call optimization is guaranteed**, so recursion is as cheap as a
  loop.
- There is no `return`: the body is an expression.

### Lambdas

```
let inc = x |-> x + 1;
let sum = (a, b) |-> a + b;
let make_adder = x |-> y |-> x + y;
```

A lambda's parameter is a name, a tuple of names, or a typed name
(`x : real |-> ...`). Lambdas as values outside a `def` need closures
**(planned)**, phase 8. **No free partial application**: use a lambda,
`x |-> f(a, x)`.

### Where clauses

Auxiliary sets defined alongside a function signature:

```
def quantize : Sample -> Bucket
where
    Sample := { x in real : -1.0 <= x < 1.0 },
    Bucket := { b in int : 0 <= b < 256 }
{
    x |-> floor((x + 1.0) * 128.0) as int
}
```

`where` is a clause, not a block. Names defined there are in scope for
both the signature and the body, and nowhere else. Type parameters stay at
the function head, not in `where`.

---

## Blocks, bindings and mutation

A block is a brace-delimited list of statements, optionally ending in an
expression that is the block's value:

```
{ let x = compute(); let y = double(x); x + y }
```

Statements are `let` and `var` bindings, assignments, loops, `break;`,
`continue;` and `expr;`. A block without a final expression has the value
`unit`.

### `let` and `var`

- `let x = e;` binds immutably; `var x = e;` binds a mutable variable.
  `var` is allowed only inside blocks.
- An annotation `let x : S = e;` checks `e` against `S` (see Boundaries).
  Without one, the variable's set is the set of `e`: `var x = a;` with
  `a : Pos` keeps `x` in `Pos`, so assigning a `real` to it is checked.
- **Shadowing** is allowed, in nested and in the same scope:
  `let x = x as Pos;`.
- Both take a pattern that can't fail:

  ```
  let (y, dy) = tangent(f)(x, dx);
  let (y, (gx, gy)) = adjoint(f)(p, 1.0);
  let Point { x, y } = p;
  ```

  Allowed: names, `_`, `name : Set` (checked like a typed `let`), and
  tuples and records of these. Patterns that can fail (literals, enum
  values, `or`) need `match`.
- A variable that is never used is a warning; name it `_x` if that's
  intended.

### Assignment

Assignment is a statement, not an expression: it has no value, and
`if x = y`, `f(x = 1)` and `a = b = 0` are syntax errors.

- `x = e`; `x += e`, `x -= e`, `x *= e`, `x /= e`, `x %= e` mean
  `x = x op e`.
- The target is a `var` followed by zero or more fields: `x`, `p.x`,
  `a.b.c`. Indexes `v[i]` come with lists **(planned)**. Assigning to a
  `let` is a compile error.
- The new value is checked against the target's set. After `p.x = e`, the
  field must be in its set and `p` in `p`'s.

### Value semantics

Two names never refer to the same mutable value. `var q = p; q.x = 9.0;`
leaves `p` unchanged. Values behave as independent copies; the
implementation shares them and copies on write (reference counting plus
copy-on-write, as in Hylo and Swift).

There are no `inout` parameters. Under value semantics, `inout` would only
be sugar for `v = f(v, k);`, which copy-on-write already performs in place
when `v` is unshared.

---

## Control flow

### If / else

```
if condition { value } else { value }
```

Both branches are blocks; the whole form is an expression. This is sugar
for `match condition { true => ..., false => ... }`. `else if` chains:

```
if a { x } else if b { y } else if c { z } else { w }
```

Without `else`, the `if` has the value `unit`, and its block must too:
`if done { count += 1; }`.

### Loops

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

- `while cond { ... }`
- `for i in [a, b) { ... }` over an `int` interval in maths notation:
  `[a, b]`, `[a, b)`, `(a, b]` or `(a, b)`. An empty interval runs zero
  times. Inside a `for` head, brackets always mean an interval; iterating
  over lists is **(planned)**.
- `break;` and `continue;` apply to the innermost loop and are errors
  outside one.

### Pattern matching

```
match expr {
    pattern => value,
    pattern when condition => value,
    ...
}
```

`match` is an expression, exhaustively checked at compile time; an arm
that can never be reached is a warning. Arms are comma-separated; trailing
comma allowed.

Patterns:

- **Literals**: `0`, `-1`, `2.5`, `"hello"`, `true`. `0.0` and `-0.0` are
  the same value.
- **Wildcard**: `_` matches anything without binding.
- **Names**: bind the matched value.
- **Tuples**: `(a, b)`, `(a, _, c)`, nested.
- **Records**: `Point { x, y: 0.0 }`.
- **Typed**: `name : Set` matches values in `Set` (and, with disjoint
  unions, selects a variant).
- **Or-patterns**: `1 or 2 or 3`. All alternatives must bind the same names
  with the same sets.
- **Guards**: `pattern when condition`. A guarded arm doesn't count toward
  exhaustiveness.

Capitalization decides what a name in a pattern does. A capitalized name
must refer to an existing enum value and matches by equality. A lowercase
name always binds. In `(First, n)`, `First` matches and `n` binds. A
capitalized name that doesn't resolve is a compile error.

#### Matching disjoint unions (planned)

Two forms, picked by the compiler based on whether variant types are
distinct:

**Distinct types: match by type.**

```
set Result := disjoint_union(int, string)

match r {
    n : int    => "got int",
    s : string => "got string",
}
```

**Duplicate types: tag enum required.**

```
set BinaryTag := { First, Second }
set IntPair := disjoint_union<BinaryTag>(int, int)

match p {
    (First, n)  => "first int",
    (Second, n) => "second int",
}
```

#### Recursive disjoint unions (planned)

Recursive types nearly always need a tag enum. Once a variant has a type
that contains (or is) the parent set, type-based discrimination breaks
down: a value of an inner type could match multiple variants. The tag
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

Building values directly requires writing `as <Set>` for every
sub-expression, which gets noisy quickly. The convention is one
**constructor helper** per variant:

```
def lit : real                    -> Expr { x |-> (Literal, x) as Expr }
def bin : (BinaryOp, Expr, Expr)  -> Expr { t |-> (Binary,  t) as Expr }
def neg : Expr                    -> Expr { e |-> (Negation, e) as Expr }

# (3 + 4) * -2
let example = bin(Mul, bin(Add, lit(3.0), lit(4.0)), neg(lit(2.0)));
```

This is convention, not a language feature: the constructors are ordinary
functions.

---

## Boundaries

Every `:` (annotation, parameter, result) asserts set membership. Where a
value of set `S` goes into a slot of set `T` (a function argument, a
function result, a typed `let` or `var`, an assignment):

- `S` is statically a subset of `T`: no check.
- `S` and `T` share a base (`real` into `Pos`): a runtime check, panicking
  with `DomainError` (`RangeError` for a function result).
- Otherwise (`int` into `real`, `bool` into `real`): a compile error.

```
def half : Pos -> Pos {
    x |-> x * 0.5          # `x * 0.5` is a `real`, checked against `Pos` on return
}

half(3.0)                  # ok, 3.0 > 0
half(-1.0)                 # panics: -1.0 is not in Pos
```

A panic aborts immediately and isn't catchable.

### Two patterns: internal vs IO

The same predicate set plays two different roles depending on where it
appears. The function's signature picks which role.

**Internal-boundary pattern.** The function takes a predicate set directly
as a parameter. The signature says: *the caller has already produced a
valid value of this set*. Inside the function, the value is trusted: no
validation, no `match`, no error handling.

If a caller passes garbage (e.g., a negative real into `half`), the
boundary check fires and the program **panics**. This is intentional:
receiving a value outside the declared domain means the calling code has a
bug, and there is no meaningful recovery; `half(-3.0)` has no correct
answer. The panic points at the broken invariant, and the programmer fixes
the bug.

**IO-boundary pattern** **(planned, with disjoint unions)**. The function
takes a raw type (`string`, `bytes`, etc.) and *checks* whether it fits a
constrained set. Bad input is part of the contract; failure is expected
and recoverable. These functions return `disjoint_union(Good, Error)`
instead of panicking.

```
def parse_positive : string -> disjoint_union(Pos, ParseError) {
    s |-> ...     # either succeeds or returns an error
}
```

The caller `match`es the result and handles each case. No panic.

**Why the split exists.** Without the internal-boundary pattern, every
function would validate its arguments and return errors, even when the
caller has *just* established the value is valid; every call site becomes
a `match` cascade. Without the IO-boundary pattern, every program would
panic on the first piece of bad user input. By splitting, validation
happens **once**, at the IO boundary, where it belongs. After that, the
validated value (`Pos`, `Username`, etc.) flows through internal functions
that trust the type.

| Use internal-boundary when... | Use IO-boundary when... |
|---|---|
| Caller controls the value (just computed it) | Value comes from the outside world (user input, file, network, parse) |
| Failure means a bug in *your* code | Failure means bad input, an expected event |
| You want the type system to enforce the invariant downstream | You want to gather errors and report them to the user |

### Casts

One cast operator: `expr as T`. It asserts that the value is in `T`, and
its result is always in `T`. Like `in`, it applies to the whole term:
`n - 1 as Nat` is `(n - 1) as Nat`, and `-1.0 as Pos` is `(-1.0) as Pos`.
A conversion inside arithmetic needs parentheses: `x * (n as real)`.

- **Widening** (`Pos as real`): always succeeds, no check.
- **Narrowing** (`x as Pos`): succeeds if the value is in `T`, otherwise
  **panics** with a `DomainError`. Needed only inside an expression;
  boundaries narrow by themselves.
- **Conversion** between `int` and `real`: `n as real`; `x as int`
  succeeds only if `x` is whole. `3.5 as int` panics: narrowing checks
  membership, not rounding. Round explicitly first (`floor`, `round`).

### Membership: `in`, `as`, `validate`

| Operator | Question | Returns | On failure |
|---|---|---|---|
| `expr in S` | Is it in S? | `bool` | — |
| `expr as S` | Assert it's in S | `S` | panics |
| `validate expr in S` **(planned)** | Check structurally | `disjoint_union(S, DomainError)` (single) / `disjoint_union(S, List<DomainError>)` (product) | propagates as data, never panics |

`validate` (planned) gives back *either* the value typed as `S` *or* a
list of every per-component `DomainError` that prevented membership. For a
product set, validation descends component-wise and gathers errors from
every position. Each `DomainError` carries the position, the offending
value, and the expected set.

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

Use `validate` at IO boundaries where bad input is expected and you want
to gather all errors at once. Use `as` at internal-trust boundaries where
the value should be valid and failure is a bug.

---

## Arithmetic and comparison

### Numeric literals

Literal shape determines the set:

- No decimal point: `int` (`5`, `0`).
- With decimal point or exponent: `real` (`5.0`, `3.14`, `2.5e10`, `1e-3`).

No literal polymorphism: `let r : real = 5` is a compile error; write
`5.0`. Mixing `int` and `real` requires `as`. Arithmetic works on the base
set: `Pos + Pos` is a `real`.

### Integers

- Overflow in `+ - * /` and unary `-` panics with `ArithmeticError`.
- `/` is Euclidean, matching `%`: `a == (a / b) * b + a % b` always holds,
  so `-7 / 2 == -4` and `-7 % 2 == 1` (C and Rust give `-3` and `-1`).
  `a / 0` panics.
- `x << n` and `x >> n` panic unless `0 <= n < 64`. `>>` is arithmetic (it
  keeps the sign): `-8 >> 1 == -4`.

### Reals

- Every operation that would leave the finite range (overflow, division by
  zero) panics with `ArithmeticError`: `1e308 * 10.0` panics instead of
  giving `inf`.
- So NaN never occurs: it needs an infinity, `0.0 / 0.0`, or an
  out-of-domain call such as `sqrt(-1.0)`, which the domain `Nonneg`
  rejects.
- `-0.0` and `0.0` are the same value (printing shows `0.0`).
- Checks that can't fail (e.g. `x * 0.5`) may be removed by the compiler.

### Remainder

`a % b` is Euclidean, on `int` and `real`: the result is always in
`[0, |b|)`, so `-7 % 3 == 2` and `-0.1 % 1.0 == 0.9`. It is the
mathematical `mod`: `i % n` is a safe wrap-around index and
`angle % two_pi` wraps a phase. `a % 0` panics.

### Equality

`==` and `!=` compare within the smallest set containing both operands:

```
(x : Pos) == (y : real)        # ok: both are real
(n : int) == (y : real)        # compile error; write `n as real == y`
```

Defined for primitives, products, records, enums and disjoint unions; not
for functions.

### Comparison chains

Comparisons chain as in mathematics: `0.0 <= x < 1.0` means
`0.0 <= x and x < 1.0`, with `x` evaluated once.

- A chain goes one way: only `<`/`<=`, only `>`/`>=`, or only `==`.
- `!=` never chains (`a != b != c` doesn't imply `a != c`).
- Mixed chains such as `a < b > c` are errors; write them with `and`.

---

## Derivatives

Every function can be differentiated. Tangent spaces are derived from sets:
`T(real) = real`; `T(int)`, `T(bool)`, enums and `string` are `Unit`;
products and records componentwise; a predicate set has the tangent space
of its base (`T(Pos) = real`).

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

- `tangent`, `adjoint` and `gradient` are reserved names used like calls.
  They transform a function at compile time: the argument is a `def` or
  built-in name (possibly qualified) or another derivative, so
  `tangent(adjoint(f))` (forward-over-reverse) works. IO functions can't be
  differentiated.
- "With respect to" is the seed: `(1.0, 0.0)` gives `∂/∂x`. The compiler
  skips work on constant zero seeds (activity analysis).
- Every operation has a derivative: `int` and `bool` parts carry `unit`,
  comparisons and `as int` have zero tangents.
- `Df(x)` as a linear-map value needs closures (planned); these forms give
  the same information without them.

### At domain boundaries

For `f : A -> B`, the derivative at `x`:

- checks `x in A`, the same check as `f(x)`;
- doesn't check tangents against `A` or `B`: tangents live in `T(A)` and
  `T(B)` (a tangent of `Pos` may be negative);
- at a boundary point (e.g. `0.0` for `Nonneg`) is the derivative of the
  code as written, usually one-sided.

A derivative that isn't finite panics with `ArithmeticError`: the
derivative of `sqrt` at `0.0` is an error, not `inf`. For `%`, with
`a = q * b + r` and whole `q`: `∂r/∂a = 1` and `∂r/∂b = -q`, one-sided at
the jumps.

---

## IO

Only `main` does IO; every other function and every top-level `let` is
pure, and importing a file has no side effects.

- `print(e)` prints any value without functions on one line, as source
  text: `1.0`, `-4`, `true`, `"text"`, `(1.0, 2.0)`,
  `Point { x: 1.0, y: 2.0 }`. Reals print in the shortest form that reads
  back as the same number. `print(a, b)` prints the tuple `(a, b)`.
  `print` must be called directly.
- `read_real()`, `read_int()`, `read_line()` read one line from stdin; bad
  input panics.

### Full IO (planned)

The design this grows into, without breaking v1 programs:

- `main : List<string> -> Unit` for command-line arguments, once lists
  exist.
- **Marked with `[io]`**: a reserved attribute identifying a function as
  having an IO effect, propagated up the call graph so callers of IO
  functions must also be `[io]`.
- **Failure is data**: IO functions return `disjoint_union(Good, IOError)`
  (broken pipe, file not found, network timeout). `print` may return
  `disjoint_union(Unit, IOError)`; `print(x);` discards it. Non-panicking
  `try_read_real()` etc. join the panicking ones.
- **Sequenced by evaluation order**: no monad, no special syntax; the
  runtime respects the block's top-to-bottom flow.
- String formatting and interpolation add functions; `print` stays.

```
[io] def read_file : Path -> disjoint_union(string, IOError)

match print("hello") {
    _ : Unit    => ...,
    e : IOError => ...,
}
```

Pure functions (no `[io]`) are guaranteed by their signature not to do IO.

---

## Lists (planned)

`List<T>` is a stdlib type: a **persistent dynamic array** with structural
sharing. Updates return new lists sharing most of the structure with the
original. Performance is roughly O(log n) for random access, append,
prepend, and update.

```
let xs : List<int> = [1, 2, 3];           # literal syntax
let doubled = map(xs, x |-> x * 2);
let first = head(xs);                      # disjoint_union(int, Unit)
let rest = tail(xs);                       # disjoint_union(List<int>, Unit)
let four = index(xs, 0);                   # disjoint_union(int, OutOfRange)
```

The `[a, b, c]` literal desugars to constructor calls on `List<T>`.

`List<T>` is **opaque**: you don't pattern-match on its variants. Instead,
the stdlib provides:

- Inspection: `length`, `is_empty`, `head`, `tail`, `index`
- Transformation: `map`, `filter`, `fold`, `reverse`, `concat`, `append`,
  `prepend`
- Search: `find`, `contains`, `position`
- Conversion: `to_string` for printable elements

A Lisp-style linked list with pattern matching on `Cons`/`Empty` is a user
definition with `disjoint_union`.

## Attributes (planned)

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

## Generics and structured sets (planned)

Type parameters are written `<T>`. There are no traits or typeclasses.
When a generic function needs operations on `T`, it takes a **structured
set**: a record of those operations. This is the mathematical notion of a
set equipped with structure. A poset is a set with an order; a monoid is a
set with an operation and an identity.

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

```
set Priority := { Low, Medium, High }

let priority_eq  = Eq<Priority>  { eq: (a, b) |-> a == b };
let priority_ord = Ord<Priority> {
    eq:   priority_eq,
    less: (a, b) |-> rank(a) < rank(b),
};

let by_age = Ord<User> { ... };          # not canonical, just a value
```

### Bounded generics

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

---

## Operators

### Symbols (raw-value operations)

- Arithmetic: `+ - * / %`
- Comparison: `== != < <= > >=`
- Bitwise: `& | ^ ~`
- Shifts: `<< >>`
- Assignment: `= += -= *= /= %=` (statements only)

### Keywords

- Declarations: `set`, `def`, `let`, `var`, `import`, `where`, `record`
- Boolean: `and`, `or`, `not`, `true`, `false`
- Set: `in`, `subset of` (planned)
- Cast: `as`
- Validation: `validate ... in ...` (planned)
- Control: `if`/`else`, `match`, `when`, `while`, `for`, `break`,
  `continue`

### Operator precedence (lowest to highest)

```
|->             (lambda; extends as far as possible)
or
and
not             (prefix)
==  !=  <  <=  >  >=     (chain one way; see Comparison chains)
in  as          (membership; apply to the whole term: `n - 1 as Nat`)
subset of       (planned)
|
^
&
<<              (shift left)
>>              (shift right; two adjacent `>` tokens)
+  -
*  /  %
-  ~            (prefix)
call, field     (postfix: f(arg), expr.field)
```

---

## Lexical

- **Source**: ASCII. Some editors render ligatures (`->` as `→`, `!=` as `≠`),
  but source text is ASCII.
- **Comments**: `#` to end of line.
- **Whitespace**: insignificant (no indentation rules).
- **Identifiers**: `[a-zA-Z_][a-zA-Z_0-9]*`. Keywords and the reserved names
  (see Prelude) can't be redefined.
- **Naming**: one fixed style. Sets and enum values are `CamelCase`;
  functions, bindings and record fields are `snake_case`. The compiler
  warns on violations. Pattern matching depends on the capitalization.
- **String literals**: `"..."` with escapes `\n \r \t \" \\ \0 \uXXXX`.
  A string can't span lines.
- **Integer literals**: `[0-9]+`, no separators, at most `2^63 - 1`;
  `-9223372036854775808` is written with its minus. `-1` is unary minus
  applied to `1`, except in patterns, where `-1` is a literal.
- **Real literals**: `[0-9]+.[0-9]+` optionally with `e[+-]?[0-9]+`, or
  `[0-9]+e[+-]?[0-9]+`. A literal that overflows to infinity is an error.
- `()` is an error; the unit value is spelled `unit`.

### Parsing rules

- A record literal can't appear directly as the condition of `if` or
  `while` or the scrutinee of `match`, because `if q == Point { ... }` is
  ambiguous with the block that follows. Wrap it in parentheses.
- An `if`, `match` or block at the start of a statement ends there, as in
  Rust: `{ if c { ... } (a, b) }` is a statement followed by a tuple, not a
  call. Elsewhere they are ordinary expressions (`1 + if a { 2 } else { 3 }`).
- `>>` is two adjacent `>` tokens, so `List<List<T>>` works.

---

## What the language deliberately omits

- References and `inout`. Values never alias (see Value semantics).
- Inheritance, interfaces, traits, typeclasses. Structured sets cover
  the same need (see Generics).
- Null, `Option`-as-language-feature (use `disjoint_union(T, Unit)`).
- Implicit conversions between `int` and `real`.
- Methods. Records have fields; `.` only reads them.
- Early returns from functions.
- Macros, reflection.
- A second floating-point type: `real` is the only one.

## Open questions and deferred features

No open questions for v1. Designed when their feature arrives:

- **Dependent sets** (#21): sets parameterized by values, such as
  `def index : (n : Nat, i : Below(n)) -> Below(n)`, and sets that depend
  on input.
- **Effect tracking and higher-order functions.** Once `[io]` is enforced,
  `map` either comes in pure and `[io]` versions or needs effect
  polymorphism. The current lean is two versions.
- **String interpolation.** Nested `concat` calls are painful. No syntax
  chosen.
- **Module privacy** (`pub`), re-exports and `import a as b`.
- **Functional record update** (`Point { ..p, x: 0.0 }`). With `var`,
  `{ var q = p; q.x = 0.0; q }` covers it. Revisit if it gets noisy.
- **Intervals as sets** (`def f : [0.0, 1.0] -> real`). In set positions
  `(A, B)` is a product, so open ends would need the ISO notation `]a, b[`.
- **Newtypes** (`set Price := new real`) for when aliases are too loose.
- **Compile-time errors for checks that always fail** (#22): `1 / 0`,
  `-1.0 as Pos`.

---

## Decision log

How the language got from the initial draft to v1, with the reasons. Code
and other docs cite these numbers.

- **A1. Mutable value semantics** (replaced "immutability"). `var`, loops
  and in-place updates, but no references. *Why:* imperative code where it
  reads better, without aliasing, which keeps reverse-mode AD tractable
  (`DESIGN.md`). → Blocks, bindings and mutation.
- **A2. Derivatives are part of the language.** `tangent`, `adjoint`,
  `gradient`, with tangent spaces from sets. *Why:* the language exists for
  AD; these two forms need no closures and compose. → Derivatives.
- **A3. Core subset first.** v1 is what this document doesn't mark
  (planned).
- **A4. Open questions.** All v1 questions settled; the rest are deferred.
  → Open questions and deferred features.
- **A5. Functions take one argument.** `f(a, b)` is `f((a, b))`. *Why:* the
  mathematical convention, and AD stays uniform: a derivative is one linear
  map `T(domain) -> T(codomain)`. Swift dropped this (SE-0110) over labels,
  defaults, overloading and `inout`, none of which Fréchet has.
  → Functions.
- **A6. Comparison chains.** One direction, `x` evaluated once. *Why:*
  predicate sets read naturally, without C's `a < b < c` trap.
  → Comparison chains.
- **A7. `real` is the only floating-point type, and always finite.** `float`
  removed; overflow panics; `-0.0 == 0.0`. *Why:* a NaN in a sensitivity
  silently spreads from far away; here the error is raised where it
  happens. It also makes LLVM's `nnan`, `ninf` and `nsz` flags sound, so
  `x * 0.0` folds to `0.0` (`LLVM.md`). → Reals.
- **A8. Derivatives at domain boundaries** are one-sided, derivatives of the
  code as written. *Why:* requiring interior points would need the interior
  of an arbitrary predicate, which isn't computable. → At domain
  boundaries.
- **A9. Mutation and loops.** `var`, assignment statements, `while`,
  `for i in [a, b)`, no `inout`, destructuring `let`, Euclidean `%`. *Why:*
  Euclidean `%` is the mathematical `mod`. `real` `%` uses `fmod` plus a
  fix-up and returns `0.0` when that fix-up rounds to `|b|`, keeping the
  `[0, |b|)` guarantee that Rust's `rem_euclid` breaks. → Blocks, bindings
  and mutation; Loops; Remainder.
- **A10. `set` declarations are aliases.** *Why:* set theory taken
  literally; subset checks stay simple; AD derives tangent spaces from
  structure anyway. The cost is no newtype safety. → Sets.
- **A11. Parsing decisions.** Among them: `as` binds like `in`, looser than
  all arithmetic, so it applies to the whole term (as in Swift and
  TypeScript; Rust binds it tightly). *Why:* the draft's order made
  `-1.0 as Pos` mean `-(1.0 as Pos)` and `n - 1 as Nat` check only `1`:
  silently wrong checks. Now forgetting parentheses around a conversion,
  `x * n as real`, is a compile error instead. `in` and `as` belong to one
  family and read the same. → Casts; Operator precedence.
- **A12. Semantic rules.** Implicit narrowing at boundaries with runtime
  checks; equality in the smallest common set; shadowing; top-level order;
  the prelude. *Why:* the draft's own `half : Pos -> Pos` needs implicit
  narrowing on return. → Boundaries; Programs and modules.
- **A13. Integers.** `i64`, Euclidean `/`, defined shifts. *Why:* Euclidean
  division agrees with Euclidean `%`; the shift rule turns LLVM undefined
  behaviour into a panic. → Integers.
- **A14. `main` and minimal IO.** IO only in `main`. *Why:* simple and
  intuitive now, and the full `[io]` design can extend it without breaking
  programs. → Running a program; IO.
- **A15. Modules and imports.** Qualified by default, Rust style. *Why:* a
  large mathematical library needs files; qualified names keep growing
  libraries from colliding. → Programs and modules.
