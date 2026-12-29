#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use ef_shader_lab::{
    WeslCompileOptions, WeslError, compile_wesl_source, validate_and_reflect_wgsl,
};

#[test]
fn misordered_import_braces_fail_closed_without_panicking() {
    let opts = WeslCompileOptions::default();
    let res = compile_wesl_source(
        "root",
        "import package::common_math } { foo;",
        &BTreeMap::new(),
        &opts,
    );
    assert!(matches!(res, Err(WeslError::Syntax { .. })));
}

#[test]
fn deeply_nested_if_expressions_blocks_and_imports_fail_closed() {
    let mut opts = WeslCompileOptions::default();
    opts.extra_flags.insert("FLAG".to_owned(), true);

    let deep_parens = format!(
        "@if({}FLAG{}) const X: u32 = 1u;",
        "(".repeat(100),
        ")".repeat(100)
    );
    assert!(matches!(
        compile_wesl_source("deep_parens", &deep_parens, &BTreeMap::new(), &opts),
        Err(WeslError::Syntax { .. })
    ));

    let deep_not = format!("@if({}FLAG) const X: u32 = 1u;", "!".repeat(100));
    assert!(matches!(
        compile_wesl_source("deep_not", &deep_not, &BTreeMap::new(), &opts),
        Err(WeslError::Syntax { .. })
    ));

    let mut deep_blocks = "const X: u32 = 1u;".to_owned();
    for _ in 0..80 {
        deep_blocks = format!("@if(FLAG) {deep_blocks}");
    }
    assert!(matches!(
        compile_wesl_source("deep_blocks", &deep_blocks, &BTreeMap::new(), &opts),
        Err(WeslError::Syntax { .. })
    ));

    let mut extra = BTreeMap::new();
    for i in 0..70 {
        extra.insert(
            format!("package::m{i}"),
            format!("import package::m{};\nconst C{i}: u32 = {i}u;", i + 1),
        );
    }
    extra.insert(
        "package::m70".to_owned(),
        "const C70: u32 = 70u;".to_owned(),
    );
    assert!(matches!(
        compile_wesl_source(
            "package::m0",
            "import package::m1;\nconst ROOT: u32 = 1u;",
            &extra,
            &opts
        ),
        Err(WeslError::Syntax { .. })
    ));
}

#[test]
fn empty_and_comment_only_wgsl_validate_cleanly_or_fail_closed() {
    let report =
        validate_and_reflect_wgsl("empty.wgsl", "// comment only\n").expect("empty module");
    assert!(report.validation_ok);
    assert!(report.entry_points.is_empty());
    assert!(report.bindings.is_empty());
}
