# Inspecting LLVM IR

How to see what the compiler and LLVM do at each stage. Verified on LLVM 18.1.3.

---

## Where to look

```
source ─► frechet ─► IR (unoptimized) ─► opt -O2 ─► IR ─► llc ─► asm/.o
                     │                             │             │
               our lowering                   what's left    real cost
```

| Stage | Answers |
|---|---|
| Unoptimized IR | Did lowering from our IR translate faithfully? |
| After `-O2` | What's left after LLVM? (cost of derivative code) |
| Assembly | Real cost: calls, register spills |

Examples below use small hand-written functions; the tools are the same
whatever produced the IR.

---

## Reading a `.ll` file

```llvm
target triple = "x86_64-pc-linux-gnu"       ; IR is target-specific

define double @f(double %x, double %y) {    ; @ global, % local; types always explicit
entry:                                      ; basic block; ends in a terminator (ret/br)
  %a  = alloca double, align 8              ; stack slot per variable
  store double %x, ptr %x1, align 8         ; params copied into slots
  %x3 = load double, ptr %x1, align 8       ; every use is a load
  %0  = fmul double %x3, %y4                ; <result> = <op> <type> <operands>
  store double %2, ptr %a, align 8          ; reassignment = another store
  ret double %a7
}

declare double @llvm.sin.f64(double) #0     ; declare = no body; llvm.* = intrinsic
attributes #0 = { ... memory(none) ... }    ; pure: may be merged or removed
```

- **SSA:** every `%value` is assigned once. Mutable variables are handled by
  stack slots (`alloca`) plus load/store. SROA/mem2reg then rebuilds SSA,
  adding phi nodes once control flow exists.
- Names like `%x3` come from `setName` plus uniquing and are cosmetic.

```sh
opt -passes=mem2reg -S demo.ll     # 16 instructions -> 4
```

---

## Toolbox

| Command | Shows |
|---|---|
| `opt -passes=<pass> -S in.ll` | Effect of one pass |
| `opt -passes='default<O2>' -print-changed=diff-quiet -S in.ll -o /dev/null` | Diff after every pass that changed something |
| `opt ... -debug-pass-manager` | Every pass that ran (~100 for O2) |
| `opt ... -pass-remarks=inline` | Why the optimizer did something |
| `opt ... -pass-remarks-missed=<pass>` | Why it *didn't* |
| `llc -O2 in.ll -o -` | x86 assembly |
| `llvm-link a.ll b.ll -S -o out.ll && lli out.ll` | Run IR directly (needs a `main`) |
| `opt -S in.ll -o /dev/null` | Verifier only |

Hand-written `main` for `lli`:
```llvm
declare double @f(double, double)
declare i32 @printf(ptr, ...)
@fmt = private constant [4 x i8] c"%f\0A\00"
define i32 @main() {
  %r = call double @f(double 2.0, double 3.0)
  call i32 (ptr, ...) @printf(ptr @fmt, double %r)
  ret i32 0
}
```

---

## Finding: what `-O` cleans up in naive derivative code

```
fn swell(x: f64, dx: f64) -> f64 {
  return cos(x * x) * (dx * x + x * dx) + sin(x * x) * 0;
}
```

After `-O`:
- **Removed:** duplicated subexpressions. `x * x` is computed once,
  `dx*x + x*dx` becomes `t + t`, user functions are inlined, and repeated
  `sin(x)` calls are merged.
- **Kept:** `fmul double %x, 0.0`, plus all the work that feeds it (`sin(x*x)` is
  computed only to be multiplied by zero).

**Why:** IEEE 754: `x * 0.0` is `-0.0` for negative `x` and `NaN` for `inf`/`NaN`.
LLVM may fold it only with the fast-math flags `nnan` + `nsz`, and codegen sets none.

**Consequence for AD:** expression swell is cheap at runtime (though not at
compile time), but known-zero tangents are not. Either the transform avoids
emitting them, or codegen opts into fast-math. `real` is always finite and
`-0.0` is unobservable (`LANGUAGE.md` A7), so `nnan`, `ninf` and `nsz` are all
sound.

---

## Assembly notes

```asm
mulsd   %xmm0, %xmm1      ; x * y
movsd   %xmm1, (%rsp)     ; spill: sin may overwrite every xmm register
callq   sin@PLT           ; intrinsic lowered to a libm call
addsd   (%rsp), %xmm0
```
The Linux x86-64 calling convention doesn't preserve float registers across
calls, so every `sin`/`cos` call in derivative code costs a spill and reload.

---

## References
- [LangRef](https://llvm.org/docs/LangRef.html): every instruction and attribute
- [Compiler Explorer](https://godbolt.org): `opt`/`llc` in the browser
- `opt -passes=dot-cfg`: CFG graphs once `if` exists (needs Graphviz)
