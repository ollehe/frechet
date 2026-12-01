# Fréchet

A small language where sets are types and derivatives are part of the
language. Functional at heart, with value-semantics mutation where it reads
better. Compiles to native code via LLVM.

```
import stats;

def f : (Pos, real) -> real {
    (x, y) |-> x * y + stats.ncdf(x)
}

def main : Unit -> Unit {
    _ |-> print(f(2.0, 3.0), gradient(f)((2.0, 3.0)))
}
```

Named after the Fréchet derivative: the derivative of `f : A -> B` is a
linear map between the tangent spaces of `A` and `B`.

## Pipeline

```
source → lexer → parser → AST → set checking → resolved tree → own IR → (AD) → LLVM IR → executable
```

Status: the front end (parsing and set checking) is done; the IR is next. See
the [roadmap](docs/roadmap.md).

## Build

Requires Rust and LLVM 18 (`llvm-18-dev`; `llvm-config` on `PATH`).

```sh
cargo build
cargo test
cargo run -- examples/black_scholes.fr            # AST as S-expressions
cargo run -- examples/black_scholes.fr --tokens   # token stream
cargo run -- examples/black_scholes.fr --check    # load imports, check; resolved tree or errors
```

## Docs

- [Language reference](docs/LANGUAGE.md)
- [Roadmap](docs/roadmap.md)
- [Design decisions](docs/DESIGN.md)
- [Inspecting LLVM IR](docs/LLVM.md)
- [Glossary](docs/GLOSSARY.md)
- [AI transparency](AI_TRANSPARENCY.md)
