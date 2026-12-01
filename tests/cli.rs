//! End-to-end tests of the `frechet` binary.

use std::process::Command;

fn run(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_frechet"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

fn example(name: &str) -> String {
    format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn prints_ast_by_default() {
    let (ok, out, _) = run(&[&example("quantize.fr")]);
    assert!(ok);
    assert!(out.starts_with("(def quantize (-> Sample Bucket)"));
}

#[test]
fn prints_tokens() {
    let (ok, out, _) = run(&[&example("overview.fr"), "--tokens"]);
    assert!(ok);
    assert!(out.starts_with("Set\nIdent(\"Pos\")\nColonEq\n"));
}

#[test]
fn reports_errors_with_location() {
    let path = format!("{}/bad.fr", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, "let x = (1;\n").unwrap();
    let (ok, _, err) = run(&[&path]);
    assert!(!ok);
    assert!(err.starts_with("error: expected `)`, found `;`"));
    assert!(err.contains("bad.fr:1:11"));
}

#[test]
fn usage_errors() {
    assert!(!run(&[]).0);
    assert!(!run(&["--bogus"]).0);
    assert!(!run(&["/nonexistent/file.fr"]).0);
    let (ok, out, _) = run(&["--help"]);
    assert!(ok && out.starts_with("usage:"));
}

#[test]
fn check_prints_resolved_tree_or_errors() {
    let (ok, out, _) = run(&[&example("overview.fr"), "--check"]);
    assert!(ok);
    assert!(
        out.contains("(def half (-> Pos Pos) (lambda (: x#5 Pos) (check (* x#5 0.5) Pos range)))"),
        "{out}"
    );

    let path = format!("{}/bad_set.fr", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, "def f : real -> real {\n    x |-> x + 1\n}\n").unwrap();
    let (ok, _, err) = run(&[&path, "--check"]);
    assert!(!ok);
    assert!(
        err.starts_with("error: `+` can't mix `int` and `real`; convert one with `as`\n"),
        "{err}"
    );
    assert!(err.contains("bad_set.fr:2:11"), "{err}");
}
