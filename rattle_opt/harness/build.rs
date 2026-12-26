use std::env;
use std::path::PathBuf;

fn main() {
    if env::var_os("CARGO_FEATURE_RATTLE_FFI").is_none() {
        return;
    }
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let lib_dir = env::var("SPRS_RATTLE_LIB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| manifest_dir.join("..").join("build"));
    let lib_dir = lib_dir.canonicalize().unwrap_or(lib_dir);
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rustc-link-lib=dylib=sprs_rattle");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{}", lib_dir.display());
    println!("cargo:rerun-if-env-changed=SPRS_RATTLE_LIB_DIR");
    println!(
        "cargo:rerun-if-changed={}",
        lib_dir.join("libsprs_rattle.so").display()
    );
}
