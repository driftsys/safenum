//! Builds the CMSIS-DSP functions for the host, when `CMSIS_DSP` names a
//! checkout of the library: their error is then measured with the same
//! reference. Without it the report has the rows of safenum only.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=CMSIS_DSP");
    let Some(root) = env::var_os("CMSIS_DSP").map(PathBuf::from) else {
        return;
    };
    let source = root.join("Source");
    cc::Build::new()
        // The configuration CMSIS-DSP has for a build on a host: plain C,
        // without the headers of an Arm core.
        .define("__GNUC_PYTHON__", None)
        .include(root.join("Include"))
        .include(root.join("PrivateInclude"))
        .file(source.join("FastMathFunctions/arm_sqrt_q31.c"))
        .file(source.join("FastMathFunctions/arm_sin_q31.c"))
        .file(source.join("FastMathFunctions/arm_cos_q31.c"))
        .file(source.join("CommonTables/arm_common_tables.c"))
        .warnings(false)
        .compile("cmsisdsp");
    println!("cargo::rustc-cfg=cmsis");
}
