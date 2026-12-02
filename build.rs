use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=hardware/kraken.cpp");
    println!("cargo:rerun-if-env-changed=CXX");
    println!("cargo:rerun-if-env-changed=AR");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output directory"));
    let object = out.join("kraken.o");
    let archive = out.join("libsrkraken.a");
    assert!(
        Command::new(env::var_os("CXX").unwrap_or_else(|| "c++".into()))
            .args(["-std=c++17", "-Wall", "-Wextra", "-Werror", "-O2", "-c", "hardware/kraken.cpp", "-o"])
            .arg(&object)
            .status()
            .expect("C++ compiler")
            .success()
    );
    assert!(
        Command::new(env::var_os("AR").unwrap_or_else(|| "ar".into()))
            .arg("crs")
            .arg(archive)
            .arg(object)
            .status()
            .expect("archiver")
            .success()
    );
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-lib=static=srkraken");
}
