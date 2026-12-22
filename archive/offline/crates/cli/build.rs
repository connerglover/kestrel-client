// SPDX-License-Identifier: GPL-3.0-only
//! Build only the two first-party guests and the dependency-free SDK.
//! No directory discovery, package hooks, nested Cargo or external source input.
use std::{env, path::PathBuf, process::Command};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let sdk = out.join("libkestrel_sdk.rlib");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_owned();
    let local_target = root.join("out/wasm");
    println!("cargo:rerun-if-env-changed=KESTREL_WASM_SYSROOT");
    let sysroot = env::var_os("KESTREL_WASM_SYSROOT")
        .map(PathBuf::from)
        .or_else(|| {
            local_target
                .join("lib/rustlib/wasm32-unknown-unknown/lib")
                .is_dir()
                .then_some(local_target)
        });
    for (name, relative) in [
        ("kestrel_sdk", "crates/sdk"),
        ("fps", "plugins/fps"),
        ("keys", "plugins/keys"),
    ] {
        let source = root.join(relative).join("src/lib.rs");
        println!("cargo:rerun-if-changed={}", source.display());
        let mut command = Command::new(env::var_os("RUSTC").unwrap());
        command
            .args([
                "--edition=2024",
                "--crate-name",
                name,
                "--target=wasm32-unknown-unknown",
                "-Cpanic=abort",
                "-Copt-level=s",
                "-Cstrip=symbols",
            ])
            .arg(source);
        if let Some(path) = &sysroot {
            command.arg("--sysroot").arg(path);
        }
        if name == "kestrel_sdk" {
            command.args(["--crate-type=rlib", "-o"]).arg(&sdk);
        } else {
            command
                .args([
                    "--crate-type=cdylib",
                    "-Clink-arg=--max-memory=4194304",
                    "-Clink-arg=--unresolved-symbols=report-all",
                    "--extern",
                ])
                .arg(format!("kestrel_sdk={}", sdk.display()))
                .arg("-o")
                .arg(out.join(format!("{name}.wasm")));
        }
        assert!(
            command.status().expect("run rustc").success(),
            "failed to build {name}. Install the matching wasm32-unknown-unknown Rust standard library."
        );
    }
}
