use crate::diag::Diagnostic;
use crate::parse_source;

fn run(src: &str) -> (Option<String>, Vec<Diagnostic>) {
    let ast = parse_source(src).unwrap_or_else(|d| panic!("parse error: {}", d.message));
    let (p, diags) = super::check(&ast);
    (p.map(|p| p.display()), diags)
}

/// Checks cleanly (warnings allowed); the resolved tree.
fn ok(src: &str) -> String {
    let (p, diags) = run(src);
    p.unwrap_or_else(|| panic!("unexpected errors: {:?}", messages(&diags)))
}

fn messages(diags: &[Diagnostic]) -> Vec<String> {
    diags.iter().map(|d| d.message.clone()).collect()
}

/// Error messages.
fn errs(src: &str) -> Vec<String> {
    messages(
        &run(src)
            .1
            .into_iter()
            .filter(Diagnostic::is_error)
            .collect::<Vec<_>>(),
    )
}

fn err(src: &str) -> String {
    let e = errs(src);
    assert_eq!(e.len(), 1, "expected one error, got {e:?}");
    e[0].clone()
}

fn warnings(src: &str) -> Vec<String> {
    messages(
        &run(src)
            .1
            .into_iter()
            .filter(|d| !d.is_error())
            .collect::<Vec<_>>(),
    )
}

/// The resolved body of `def it : <sig> { <body> }`.
fn body(sig: &str, body: &str) -> String {
    let out = ok(&format!("def it : {sig} {{ {body} }}"));
    let start = out.find("(lambda").unwrap();
    out[start..]
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .to_string()
}

#[test]
fn shadowing_makes_new_variables() {
    assert_eq!(
        body(
            "real -> real",
            "x |-> { let x = x * 2.0; let x = x + 1.0; x }"
        ),
        "(lambda (: x#3 real) (block (let (: x#4 real) (* x#3 2.0)) (let (: x#5 real) (+ x#4 1.0)) x#5))"
    );
}

#[test]
fn unknown_and_misused_names() {
    assert_eq!(err("let a = b;"), "unknown name `b`");
    assert_eq!(err("let a = Pos;"), "`Pos` is a set, not a value");
    assert_eq!(
        err("let x = 1; def f : x -> real { y |-> 1.0 }"),
        "`x` is a value, not a set"
    );
    assert_eq!(
        err("def f : Foo -> real { y |-> 1.0 }"),
        "unknown set `Foo`"
    );
    assert_eq!(
        err("let t = tangent;"),
        "`tangent` must be applied to a function, as in `tangent(f)`"
    );
    assert_eq!(err("let unit = 1;"), "`unit` is reserved");
    assert_eq!(
        err("set real := int"),
        "`real` is a primitive set and can't be redefined"
    );
}

#[test]
fn declarations_in_any_order() {
    // Mutual recursion and a set used before its declaration.
    ok(
        "def even : Nat -> bool { n |-> if n == 0 { true } else { odd((n - 1) as Nat) } }
        def odd : Nat -> bool { n |-> if n == 0 { false } else { even((n - 1) as Nat) } }
        def g : Small -> int { n |-> n }
        set Small := { n in int : n < 10 }",
    );
    assert_eq!(
        err("def f : int -> int { x |-> x } def f : int -> int { x |-> x }"),
        "function `f` is already defined"
    );
    assert_eq!(
        err("set A := B set B := A"),
        "set `A` is defined in terms of itself"
    );
}

#[test]
fn where_sets_are_local() {
    ok("def f : S -> int where S := { n in int : n > 1 } { n |-> n }");
    assert_eq!(
        err(
            "def f : S -> int where S := { n in int : n > 1 } { n |-> n }
             def g : S -> int { n |-> n }"
        ),
        "unknown set `S`"
    );
}

#[test]
fn boundaries_insert_checks() {
    // Return: `real` into `Pos` is a runtime check.
    assert_eq!(
        body("Pos -> Pos", "x |-> x * 0.5"),
        "(lambda (: x#3 Pos) (check (* x#3 0.5) Pos range))"
    );
    // Argument: `Pos` into `real` is a subset; no check.
    assert_eq!(
        body("Pos -> real", "x |-> sin(x)"),
        "(lambda (: x#3 Pos) (call sin x#3))"
    );
    // Typed `let`: narrowing is a check in the pattern.
    assert_eq!(
        body("real -> real", "x |-> { let y : Pos = x; y }"),
        "(lambda (: x#3 real) (block (let (in Pos (: y#4 Pos)) x#3) y#4))"
    );
    assert_eq!(
        err("def f : real -> real { x |-> 1 }"),
        "expected `real`, found `int`; convert with `as real`"
    );
    assert_eq!(err("let x : bool = 1.0;"), "expected `bool`, found `real`");
}

#[test]
fn subset_reasoning_is_syntactic() {
    // Aliases are the same set; a separately written predicate is not.
    assert_eq!(body("Pos -> Pos", "x |-> x"), "(lambda (: x#3 Pos) x#3)");
    let out = ok("set P := { x in real : x > 0.0 } def f : P -> Pos { x |-> x }");
    assert!(out.contains("(check x#4 Pos range)"), "{out}");
}

#[test]
fn records_are_structural() {
    ok("set Point := record { x: real, y: real }
        set P2 := record { y: real, x: real }
        def f : Point -> P2 { p |-> p }");
}

#[test]
fn arithmetic() {
    assert_eq!(
        body("(Pos, Pos) -> real", "(a, b) |-> a + b % b"),
        "(lambda (tuple (: a#3 Pos) (: b#4 Pos)) (+ a#3 (% b#4 b#4)))"
    );
    assert_eq!(
        err("let a = 1 + 2.0;"),
        "`+` can't mix `int` and `real`; convert one with `as`"
    );
    assert_eq!(
        err("let a = 1.0 & 2.0;"),
        "`&` needs `int` operands, found `real` and `real`"
    );
    assert_eq!(
        err("let a = 1 and true;"),
        "`and` needs `bool` operands, found `int` and `bool`"
    );
    assert_eq!(err("let a = -true;"), "`neg` can't be applied to `bool`");
}

#[test]
fn equality_and_chains() {
    ok("def f : (Pos, real) -> bool { (a, b) |-> a == b }");
    assert_eq!(err("let a = 1 == 1.0;"), "can't compare `int` with `real`");
    assert_eq!(
        err("let a = sin == cos;"),
        "functions can't be compared with `==`"
    );
    assert_eq!(
        body("real -> bool", "x |-> 0.0 <= x < 1.0"),
        "(lambda (: x#3 real) (chain 0.0 <= x#3 < 1.0))"
    );
    assert_eq!(
        err("let a = 0 < 1.0 <= 2.0;"),
        "`<` can't mix `int` and `real`; convert one with `as`"
    );
}

#[test]
fn casts() {
    assert_eq!(
        body("int -> real", "n |-> n as real"),
        "(lambda (: n#3 int) (int->real n#3))"
    );
    assert_eq!(
        body("real -> Nat", "x |-> x as Nat"),
        "(lambda (: x#3 real) (check (real->int x#3) Nat domain))"
    );
    assert_eq!(
        body("Pos -> real", "x |-> x as real"),
        "(lambda (: x#3 Pos) x#3)"
    );
    assert_eq!(err("let a = true as real;"), "can't cast `bool` to `real`");
}

#[test]
fn calls_take_one_argument() {
    assert_eq!(
        body("(real, real) -> real", "(a, b) |-> it(a, b)"),
        "(lambda (tuple (: a#3 real) (: b#4 real)) (call it (tuple a#3 b#4)))"
    );
    assert_eq!(
        err("let a = 1; let b = a(2);"),
        "this is a `int`, not a function"
    );
    assert_eq!(
        err("let a = sqrt(true);"),
        "expected `Nonneg`, found `bool`"
    );
}

#[test]
fn derivatives() {
    let src = "def f : (real, int) -> real { (x, n) |-> x }";
    let out = ok(&format!(
        "{src} let t = tangent(f); let a = adjoint(f); let g = gradient(f); let h = tangent(tangent(f));"
    ));
    assert!(
        out.contains("(: t#3 ((real, int), (real, Unit)) -> (real, real))"),
        "{out}"
    );
    assert!(
        out.contains("(: a#4 ((real, int), real) -> (real, (real, Unit)))"),
        "{out}"
    );
    assert!(out.contains("(: g#5 (real, int) -> (real, Unit))"), "{out}");
    assert!(out.contains("(tangent (tangent f))"), "{out}");
    assert_eq!(
        err("def f : real -> int { x |-> 1 } let g = gradient(f);"),
        "`gradient` needs a function returning `real`, found `int`"
    );
    assert_eq!(
        err("let s = sin; let t = tangent(s);"),
        "a derivative takes a `def` or built-in function, not a variable"
    );
    assert_eq!(
        err("let t = tangent(1.0);"),
        "a derivative takes a function name, as in `tangent(f)`"
    );
}

#[test]
fn records() {
    let point = "set Point := record { x: real, y: real }";
    ok(&format!(
        "{point} let p = Point {{ y: 2.0, x: 1.0 }}; let q = p.x;"
    ));
    assert_eq!(
        err(&format!("{point} let p = Point {{ x: 1.0 }};")),
        "missing field `y` in `Point`"
    );
    assert_eq!(
        err(&format!(
            "{point} let p = Point {{ x: 1.0, y: 2.0, z: 3.0 }};"
        )),
        "`Point` has no field `z`"
    );
    assert_eq!(
        err(&format!(
            "{point} let p = Point {{ x: 1.0, x: 1.0, y: 2.0 }};"
        )),
        "field `x` is given twice"
    );
    assert_eq!(
        err(&format!(
            "{point} let p = Point {{ x: 1.0, y: 2.0 }}; let z = p.z;"
        )),
        "`record { x: real, y: real }` has no field `z`"
    );
    assert_eq!(err("let p = Pos { x: 1.0 };"), "`Pos` is not a record set");
    assert_eq!(
        err("let a = 1.0; let b = a.x;"),
        "`.x` needs a record, found `real`"
    );
}

#[test]
fn statements() {
    assert_eq!(
        err("def f : int -> int { n |-> { let x = n; x = 1; x } }"),
        "can't assign to `x`: it's a `let`; declare it with `var` to change it"
    );
    assert_eq!(
        err("def f : int -> int { n |-> { break; n } }"),
        "`break` outside a loop"
    );
    assert_eq!(
        err("def f : real -> int { x |-> { for i in [0, x) { } 1 } }"),
        "`for` needs `int` endpoints, found `real`"
    );
    assert_eq!(
        err("def f : bool -> int { b |-> { if b { 1 } 2 } }"),
        "an `if` without `else` can't produce a value; add an `else`, or end the block with `;`"
    );
    assert_eq!(
        err("def f : int -> int { n |-> if n { 1 } else { 2 } }"),
        "expected `bool`, found `int`"
    );
    assert_eq!(
        err("def f : bool -> int { b |-> if b { 1 } else { 2.0 } }"),
        "`if` branches have different sets: `int` and `real`"
    );
}

#[test]
fn assignment_checks_and_rechecks() {
    // `x += e` is `x = x + e`, checked against the variable's set.
    assert_eq!(
        body("Pos -> Pos", "a |-> { var x = a; x -= 1.0; x }"),
        "(lambda (: a#3 Pos) (block (let (: x#4 Pos) a#3) (= x#4 (check (- x#4 1.0) Pos domain)) x#4))"
    );
    // Writing a field of a predicate-set record rechecks the whole record.
    let out = ok("set Point := record { x: real, y: real }
                  set Diag := { p in Point : p.x == p.y }
                  def f : Diag -> Point { d |-> { var e = d; e.x = 1.0; e } }");
    assert!(out.contains("(= e#5.0 1.0 (recheck 0 Diag))"), "{out}");
}

#[test]
fn let_patterns() {
    assert_eq!(
        body("(real, int) -> int", "p |-> { let (a, n : Nat) = p; n }"),
        "(lambda (: p#3 (real, int)) (block (let (tuple (: a#4 real) (in Nat (: n#5 Nat))) p#3) n#5))"
    );
    assert_eq!(
        err("let (a, b) = 1.0;"),
        "a tuple pattern of 2 can't match a `real`"
    );
    assert_eq!(
        err("let (a, b) = (1, 2, 3);"),
        "a tuple pattern of 2 can't match a `(int, int, int)`"
    );
    assert_eq!(err("let x : bool = 1;"), "expected `bool`, found `int`");
}

#[test]
fn match_exhaustiveness() {
    ok(
        "def f : (bool, bool) -> int { p |-> match p { (true, _) => 1, (false, true) => 2, (_, false) => 3 } }",
    );
    assert_eq!(
        err("def f : (bool, bool) -> int { p |-> match p { (true, _) => 1, (false, true) => 2 } }"),
        "`match` doesn't cover every value; add a `_` arm"
    );
    assert_eq!(
        err("def f : int -> int { n |-> match n { 0 => 1, 1 or 2 => 2 } }"),
        "`match` doesn't cover every value; add a `_` arm"
    );
    // A guarded arm doesn't count; a set test isn't complete.
    assert_eq!(
        err("def f : real -> int { x |-> match x { y when y > 0.0 => 1 } }"),
        "`match` doesn't cover every value; add a `_` arm"
    );
    assert_eq!(
        err("def f : real -> int { x |-> match x { p : Pos => 1 } }"),
        "`match` doesn't cover every value; add a `_` arm"
    );
    assert_eq!(
        warnings("def f : bool -> int { b |-> match b { _ => 1, true => 2 } }"),
        ["unreachable arm: earlier arms match every value it does"]
    );
    // -0.0 and 0.0 are the same value (A7).
    assert_eq!(
        warnings("def f : real -> int { x |-> match x { 0.0 => 1, -0.0 => 2, _ => 3 } }"),
        ["unreachable arm: earlier arms match every value it does"]
    );
}

#[test]
fn or_patterns_bind_the_same_names() {
    ok("def f : (int, int) -> int { p |-> match p { (0, n) or (n, 0) => n, _ => 0 } }");
    assert_eq!(
        err("def f : (int, int) -> int { p |-> match p { (0, n) or (1, _) => 1, _ => 0 } }"),
        "`n` must be bound in every alternative"
    );
    assert_eq!(
        err("def f : (int, bool) -> int { p |-> match p { (n, true) or (0, n) => 1, _ => 0 } }"),
        "`n` is a `bool` here but a `int` in the first alternative"
    );
}

#[test]
fn match_patterns_must_fit() {
    assert_eq!(
        err("def f : int -> int { n |-> match n { 1.0 => 1, _ => 0 } }"),
        "this pattern is a `real`, but the value is a `int`"
    );
    assert_eq!(
        err("def f : int -> int { n |-> match n { Red => 1, _ => 0 } }"),
        "unknown enum value `Red`; enumerated sets aren't supported yet"
    );
}

#[test]
fn top_level_order() {
    ok("let a = 1; let b = a + 1;");
    assert_eq!(err("let b = a + 1; let a = 1;"), "unknown name `a`");
    // Through a function: `f` reads `a` before it's initialized.
    assert_eq!(
        err("def f : int -> int { n |-> n + a } let b = f(1); let a = 1;"),
        "`a` is used before it's defined: this `let` calls `f`, which reads it"
    );
    ok("let a = 1; def f : int -> int { n |-> n + a } let b = f(1);");
    // A set's predicate may read a top-level `let`, even a later one.
    let out = ok("set Small := { n in int : n < lim } let lim = 10; let a = 3 as Small;");
    assert!(
        out.contains("(let (: a#5 Small) (check 3 Small domain))"),
        "{out}"
    );
    // But a check against the set must not run before `lim` exists.
    assert_eq!(
        err("set Small := { n in int : n < lim } let a = 3 as Small; let lim = 10;"),
        "`lim` is used before it's defined: this `let` checks a set whose predicate reads it"
    );
    assert_eq!(
        err("set Small := { n in int : n < lim }
             def f : int -> Small { n |-> n }
             let a = f(3); let lim = 10;"),
        "`lim` is used before it's defined: this `let` calls `f`, which reads it"
    );
}

#[test]
fn unsupported_features() {
    assert_eq!(
        err("def f : real -> real { x |-> { let g = y |-> y; x } }"),
        "function values (`|->` outside a `def`) aren't supported yet; closures come in phase 8"
    );
}

#[test]
fn naming_style_warnings() {
    assert_eq!(
        warnings("set small := int def Bad : int -> int { myVar |-> myVar }"),
        [
            "set `small` should be CamelCase",
            "`Bad` should be snake_case",
            "`myVar` should be snake_case"
        ]
    );
}

#[test]
fn errors_are_collected_and_dont_cascade() {
    // Two independent errors; the bad name doesn't cause follow-up errors.
    assert_eq!(
        errs("def f : real -> real { x |-> nope + 1.0 } def g : int -> int { n |-> n + 1.0 }"),
        [
            "unknown name `nope`",
            "`+` can't mix `int` and `real`; convert one with `as`"
        ]
    );
}

#[test]
fn io_only_in_main() {
    let out = ok(
        "def main : Unit -> Unit { _ |-> { let x = read_real(); print(x * 2.0); print(x, true, \"s\"); } }",
    );
    assert!(
        out.contains("(do (call print (tuple x#4 true \"s\")))"),
        "{out}"
    );
    assert_eq!(
        err("def f : real -> real { x |-> { print(x); x } }"),
        "`print` can only be used in `main`; other functions are pure"
    );
    assert_eq!(
        err("let x = read_real();"),
        "`read_real` can only be used in `main`; other functions are pure"
    );
    assert_eq!(
        err("def main : Unit -> Unit { _ |-> print(sin) }"),
        "can't print a `real -> real`"
    );
    assert_eq!(
        err("def main : Unit -> Unit { _ |-> { let p = print; p(sin); } }"),
        "`print` must be called directly, as in `print(x)`"
    );
    assert_eq!(
        err("def main : Unit -> Unit { _ |-> { let t = tangent(read_real); } }"),
        "can't differentiate `read_real`: it does IO"
    );
}

#[test]
fn main_is_the_entry_point() {
    assert_eq!(
        err("def main : int -> Unit { n |-> unit }"),
        "`main` must be a `Unit -> Unit`"
    );
    assert_eq!(
        err(
            "def main : Unit -> Unit { _ |-> unit } def f : int -> int { n |-> { main(unit); n } }"
        ),
        "`main` is the program's entry point; it can't be called or used as a value"
    );
    // Top-level `let`s are pure constants, evaluated before `main`.
    ok("let rate = 0.05; def main : Unit -> Unit { _ |-> print(rate) }");
}

#[test]
fn unused_variable_warnings() {
    assert_eq!(
        warnings("def f : (int, int) -> int { (a, b) |-> { let c = 1; let _d = 2; a } }"),
        [
            "`b` is never used; name it `_b` if that's intended",
            "`c` is never used; name it `_c` if that's intended"
        ]
    );
    // Top-level constants are for others to use; no warning.
    assert!(warnings("let unused = 1;").is_empty());
    // A variable only assigned still counts as used.
    assert!(warnings("def f : int -> int { n |-> { var x = 0; x = n; n } }").is_empty());
}
