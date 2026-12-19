//! Builds the CMSIS-DSP functions for the target, with clang, from the
//! checkouts that `CMSIS_DSP` and `CMSIS_CORE` name (`just compare-fetch`).
//! The objects go to the linker as they are: no archiver of the target is
//! needed.

use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo::rerun-if-env-changed=CMSIS_DSP");
    println!("cargo::rerun-if-env-changed=CMSIS_CORE");
    let dsp = PathBuf::from(env::var_os("CMSIS_DSP").expect("CMSIS_DSP: the CMSIS-DSP checkout"));
    let core = PathBuf::from(env::var_os("CMSIS_CORE").expect("CMSIS_CORE: the CMSIS checkout"));
    let source = dsp.join("Source");
    let objects = cc::Build::new()
        .compiler("clang")
        // The processor of the Rust target, thumbv7em-none-eabi, and the
        // optimisation level of the Rust release profile.
        .flag("-mcpu=cortex-m4")
        .flag("-mfloat-abi=soft")
        .flag("-ffreestanding")
        .opt_level(3)
        // The two headers of the C library that CMSIS-DSP includes, as
        // declarations: the functions measured here call none of them.
        .include("include")
        .include(dsp.join("Include"))
        .include(dsp.join("PrivateInclude"))
        .include(core.join("CMSIS/Core/Include"))
        .file(source.join("FastMathFunctions/arm_sqrt_q31.c"))
        .file(source.join("FastMathFunctions/arm_sin_q31.c"))
        .file(source.join("FastMathFunctions/arm_cos_q31.c"))
        .file(source.join("CommonTables/arm_common_tables.c"))
        .warnings(false)
        .compile_intermediates();
    for object in objects {
        println!("cargo::rustc-link-arg={}", object.display());
    }
}
