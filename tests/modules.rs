//! Programs spread over several files: `import` (LANGUAGE.md A15).

use frechet::modules::{SourceMap, load};
use std::path::PathBuf;

/// Writes `files` (path, source) into a fresh directory; the first is the root.
fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("modules")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    for (path, src) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, src).unwrap();
    }
    dir.join(files[0].0)
}

/// The resolved tree, or the rendered errors.
fn check(name: &str, files: &[(&str, &str)]) -> Result<String, String> {
    let root = project(name, files);
    let mut map = SourceMap::default();
    let modules = load(&root, &mut map).map_err(|d| map.render(&d))?;
    let (program, diags) = frechet::sema::check_modules(&modules);
    let rendered: String = diags.iter().map(|d| map.render(d)).collect();
    program.map(|p| p.display()).ok_or(rendered)
}

const STATS: &str = "set Prob := { p in real : 0.0 <= p <= 1.0 }
def ncdf : real -> Prob { x |-> 0.5 * (1.0 + erf(x / sqrt(2.0))) }
let half = 0.5;
";

#[test]
fn qualified_names() {
    let out = check(
        "qualified",
        &[
            (
                "main.fr",
                "import stats;\ndef f : real -> stats.Prob { x |-> stats.ncdf(x * stats.half) }",
            ),
            ("stats.fr", STATS),
        ],
    )
    .unwrap();
    assert!(out.contains("(def stats.ncdf (-> real Prob)"), "{out}");
    assert!(out.contains("(call stats.ncdf (* x#"), "{out}");
}

#[test]
fn selected_names_are_also_unqualified() {
    let out = check(
        "selected",
        &[
            (
                "main.fr",
                "import stats.{ncdf, Prob};\ndef f : real -> Prob { x |-> ncdf(x) }",
            ),
            ("stats.fr", STATS),
        ],
    )
    .unwrap();
    assert!(
        out.contains("(def f (-> real Prob) (lambda (: x#6 real) (call stats.ncdf x#6)))"),
        "{out}"
    );
}

#[test]
fn nested_paths_and_shared_imports() {
    // `a` and `b` both import `util`; it's loaded once.
    let out = check(
        "nested",
        &[
            (
                "main.fr",
                "import lib.a;\nimport lib.b;\nlet x = a.f(1) + b.g(2);",
            ),
            (
                "lib/a.fr",
                "import util;\ndef f : int -> int { n |-> util.inc(n) }",
            ),
            (
                "lib/b.fr",
                "import util;\ndef g : int -> int { n |-> util.inc(n) }",
            ),
            ("lib/util.fr", "def inc : int -> int { n |-> n + 1 }"),
        ],
    )
    .unwrap();
    assert_eq!(out.matches("(def lib.util.inc").count(), 1, "{out}");
    assert!(out.contains("(def lib.a.f"), "{out}");
}

#[test]
fn unknown_members_and_modules() {
    let err = check(
        "unknown",
        &[
            ("main.fr", "import stats;\nlet p = stats.nope;"),
            ("stats.fr", STATS),
        ],
    )
    .unwrap_err();
    assert!(
        err.starts_with("error: module `stats` has no `nope`\n --> "),
        "{err}"
    );
    assert!(err.contains("main.fr:2:15"), "{err}");

    let err = check(
        "unknown_set",
        &[("main.fr", "def f : geo.Point -> real { p |-> 1.0 }")],
    )
    .unwrap_err();
    assert!(err.starts_with("error: unknown module `geo`"), "{err}");

    let err = check(
        "unknown_selected",
        &[("main.fr", "import stats.{nope};"), ("stats.fr", STATS)],
    )
    .unwrap_err();
    assert!(
        err.starts_with("error: module `stats` has no `nope`"),
        "{err}"
    );
}

#[test]
fn a_module_name_alone_is_not_a_value() {
    let err = check(
        "bare",
        &[
            ("main.fr", "import stats;\nlet s = stats;"),
            ("stats.fr", STATS),
        ],
    )
    .unwrap_err();
    assert!(
        err.starts_with("error: `stats` is a module; use `stats.name`"),
        "{err}"
    );
}

#[test]
fn clashes_with_own_names() {
    let err = check(
        "clash",
        &[
            (
                "main.fr",
                "import stats.{ncdf};\ndef ncdf : real -> real { x |-> x }",
            ),
            ("stats.fr", STATS),
        ],
    )
    .unwrap_err();
    assert!(
        err.starts_with("error: `ncdf` is already defined in this file"),
        "{err}"
    );
}

#[test]
fn errors_point_into_the_imported_file() {
    let err = check(
        "error_in_import",
        &[
            ("main.fr", "import bad;"),
            ("bad.fr", "def f : int -> int {\n    n |-> n + 1.0\n}"),
        ],
    )
    .unwrap_err();
    assert!(err.contains("bad.fr:2:11"), "{err}");
}

#[test]
fn missing_files_and_cycles() {
    let err = check("missing", &[("main.fr", "import nowhere;")]).unwrap_err();
    assert!(err.starts_with("error: can't find `"), "{err}");
    assert!(err.contains("nowhere.fr`"), "{err}");

    let err = check(
        "cycle",
        &[
            ("main.fr", "import a;"),
            ("a.fr", "import b;"),
            ("b.fr", "import a;"),
        ],
    )
    .unwrap_err();
    assert!(err.starts_with("error: import cycle: a -> b -> a"), "{err}");
}

#[test]
fn imported_constants_initialize_first() {
    // `stats` comes first, so its `let`s exist before the root's run.
    check(
        "init",
        &[
            ("main.fr", "import stats;\nlet h = stats.half * 2.0;"),
            ("stats.fr", STATS),
        ],
    )
    .unwrap();
}
