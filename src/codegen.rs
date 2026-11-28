//! IR -> LLVM IR via inkwell. Phase 4.

use inkwell::context::Context;

/// Toolchain smoke test: builds `double id(double x) { return x; }` and returns its IR.
pub fn smoke_test() -> String {
    let ctx = Context::create();
    let module = ctx.create_module("smoke");
    let builder = ctx.create_builder();
    let f64t = ctx.f64_type();

    let func = module.add_function("id", f64t.fn_type(&[f64t.into()], false), None);
    builder.position_at_end(ctx.append_basic_block(func, "entry"));
    let x = func.get_nth_param(0).unwrap();
    builder.build_return(Some(&x)).unwrap();

    module.verify().unwrap();
    module.print_to_string().to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn llvm_links_and_emits_ir() {
        assert!(super::smoke_test().contains("define double @id(double %0)"));
    }
}
