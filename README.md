# Fréchet

A small language where sets are types and derivatives are part of the
language. Functional at heart, with value-semantics mutation where it reads
better. Compiles to native code via LLVM.

```
set Pos := { x in real : x > 0.0 }

def f : (Pos, real) -> real {
    (x, y) |-> x * y + sin(x)
}
```

Named after the Fréchet derivative: the derivative of `f : A -> B` is a
linear map between the tangent spaces of `A` and `B`.

## Pipeline

```
source → lexer → parser → AST → set checking → own IR → (AD) → LLVM IR → executable
```

## Build

Requires Rust and LLVM 18 (`llvm-18-dev`; `llvm-config` on `PATH`).

```sh
cargo build
cargo test
cargo run -- examples/black_scholes.fr            # AST as S-expressions
cargo run -- examples/black_scholes.fr --tokens   # token stream
```

## Docs

- [Language reference](docs/LANGUAGE.md)
- [Roadmap](docs/roadmap.md)
- [Design decisions](docs/DESIGN.md)
- [Inspecting LLVM IR](docs/LLVM.md)
- [Glossary](docs/GLOSSARY.md)
- [AI transparency](AI_TRANSPARENCY.md)
