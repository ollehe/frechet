//! Every program in examples/ must load, parse and check without errors or warnings.

use frechet::modules::{SourceMap, load};

#[test]
fn all_examples_check() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "fr") {
            let mut map = SourceMap::default();
            let modules = load(&path, &mut map).unwrap_or_else(|d| panic!("{}", map.render(&d)));
            let (program, diags) = frechet::sema::check_modules(&modules);
            let rendered: String = diags.iter().map(|d| map.render(d)).collect();
            assert!(program.is_some(), "{rendered}");
            assert!(diags.is_empty(), "warnings:\n{rendered}");
            count += 1;
        }
    }
    assert!(count > 0, "no examples found");
}
