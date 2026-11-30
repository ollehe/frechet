//! Every program in examples/ must parse.

#[test]
fn all_examples_parse() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/examples");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "fr") {
            let src = std::fs::read_to_string(&path).unwrap();
            if let Err(d) = frechet::parse_source(&src) {
                panic!("{}", d.render(&path.display().to_string(), &src));
            }
            count += 1;
        }
    }
    assert!(count > 0, "no examples found");
}
