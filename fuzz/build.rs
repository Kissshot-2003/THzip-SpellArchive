//! MSVC 下只给 fuzz 可执行文件补上 `/INCLUDE:main`。
//!
//! cargo-fuzz 默认把 `/include:main` 塞进全局 RUSTFLAGS，用来强制链接器从
//! libFuzzer 的静态库里拉出 `main` 符号。但全局生效会波及依赖：sevenz-rust2
//! 声明了 `crate-type = ["cdylib", "rlib"]`，它的 DLL 链接时也会被要求解析
//! `main`，直接报 `LNK2001: unresolved external symbol main`。
//!
//! 所以 workflow 用 `--no-include-main-msvc` 关掉全局注入，改在这里按目标
//! 可执行文件逐个补——`rustc-link-arg-bin` 只作用于指定 bin 的链接，DLL 不受影响。
fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }

    for bin in [
        "classify",
        "zip_central_directory",
        "sevenz_header",
        "tar_header",
        "fuzz_path_sanitize",
    ] {
        println!("cargo:rustc-link-arg-bin={bin}=/INCLUDE:main");
    }
}
