# AI Transparency

In this project I've used Claude Code as a coding assistant in the following ways:

- Boilerplate generation (project setup, LLVM toolchain smoke test)
- The front end: lexer and parser (phase 1) and semantic analysis (phase 2), since I'm building a front end in a separate project; the focus here is the IR, LLVM and AD, which I write myself
- Concept explainer (as this is a learning opportunity)
- Unit test generator and comment generator
- Fixing any obvious mistakes I make
- Design decisions and architectural feedback (e.g. AD approach, IR design, language semantics)
- Code review and acting as a sounding board for language design

The language design is my own. The goal of this project is to learn compiler construction, LLVM and automatic differentiation. Claude is used as a tool to accelerate that process, not to replace the understanding behind it.
