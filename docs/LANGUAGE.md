# Fréchet Language Reference

> **Status:** initial draft (below), plus the amendments in this section. Where
> they conflict, the amendments win. Fold them into the draft once settled.

## Amendments

### A1. Mutable value semantics (replaces "Immutability")

The commitment *"Immutability. No assignment, no mutation, no implicit shared
state"* becomes:

- **Immutable by default; mutation is opt-in** (`let mut`, syntax TBD).
- **Loops are allowed** alongside recursion.
- **In-place updates** of locally owned values (e.g. `v[i] = x`) and `inout`
  parameters are allowed.
- **No references.** Two names never refer to the same mutable value. Values
  behave as independent copies. The implementation uses reference counting
  plus copy-on-write. Prior art: Hylo (formerly Val), Swift value types.

**Why:** imperative code where it reads better, without aliasing, which keeps
AD tractable (`DESIGN.md`).

### A2. Derivatives are part of the language

A derivative operator on functions is a core feature, with tangent spaces
derived from sets (`real` → `real`, products/records componentwise,
`int`/`bool`/enums/`string` → `Unit`, predicate sets → tangent space of the
base set). Syntax and semantics are open (phase 5).

### A3. Core subset (v1)

Implemented first:
`real`, `int`, `bool`; predicate sets with boundary checks; products and
records; `def f : A -> B`; `|->`; `let` blocks; `if`/`match`; recursion;
the derivative operator.

Later: closures, disjoint unions, generics, `let mut`/loops/in-place updates.
Deferred: strings, lists, IO, `validate`, attributes, modules.

### A4. New open questions

- **Does `real` exclude NaN/inf after every operation, or only at
  boundaries?** `1e308 * 10.0` overflows. Checking every operation costs
  speed. Checking only at boundaries means fast-math flags (`nnan`, `ninf`)
  are unsound, so LLVM can't fold `x * 0.0` (see `LLVM.md`).
- Does the derivative of `f : Pos -> Pos` check its input is in `Pos`?
- Syntax for `mut`, loops, in-place update, `inout`.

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

- **Primitives**: `int`, `real`, `float`, `bool`, `string`, `byte`, `codepoint`.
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
- `real` — finite floating-point. Excludes `NaN` and `±inf`. **The default
  for fractional numbers.** Not the mathematical reals.
- `float` — full IEEE 754. `real subset of float`.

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
    Sample := { x in real : -1.0 <= x and x <= 1.0 },
    Bucket := { b in int : 0 <= b and b < 256 }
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

- **Widening** (`int as real`, `real as float`, `Pos as real`): always
  succeeds.
- **Narrowing** (`real as int`, `real as Pos`, `float as real`): succeeds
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

- Arithmetic: `+ - * /`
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
*  /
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

- **Modules and imports.** Not designed. Every example assumes one flat
  namespace.
- **Is a `set` declaration an alias or a new type?** Read as set theory,
  `set A := string` names an existing set, and subset checks assume this.
  `route_matcher.lang` assumes the opposite: `Literal` and `Parameter` are
  both `string` but are matched as distinct variants. One of them has to
  change.
- **Effect tracking and higher-order functions.** Once `[io]` is
  enforced, `map` either comes in pure and `[io]` versions or needs effect
  polymorphism. The current lean is two versions.
- **String interpolation.** Nested `concat` calls are painful
  (`json.lang`). No syntax chosen.
- **Functional record update** (`Point { ..p, x: 0.0 }`). Useful because
  records are immutable. Not decided.
