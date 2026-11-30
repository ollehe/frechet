use std::process::ExitCode;

const USAGE: &str = "usage: frechet <file> [--tokens | --ast]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut path = None;
    let mut mode = "--ast";
    for a in &args {
        match a.as_str() {
            "--tokens" | "--ast" => mode = a,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            _ if a.starts_with('-') || path.is_some() => {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            }
            _ => path = Some(a.as_str()),
        }
    }
    let Some(path) = path else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read {path}: {e}");
            return ExitCode::FAILURE;
        }
    };

    let result = if mode == "--tokens" {
        frechet::lexer::lex(&src)
            .map(|toks| toks.iter().map(|t| format!("{:?}\n", t.tok)).collect())
    } else {
        frechet::parse_source(&src).map(|p| format!("{p}\n"))
    };
    match result {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(d) => {
            eprint!("{}", d.render(path, &src));
            ExitCode::FAILURE
        }
    }
}
