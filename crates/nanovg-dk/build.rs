// SPDX-License-Identifier: Zlib

//! Compiles the shaders with `uam`, which comes with the package `uam` of devkitPro.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

const SHADERS: [(&str, &str); 3] = [
    ("fill_vsh", "vert"),
    ("fill_aa_fsh", "frag"),
    ("fill_fsh", "frag"),
];

fn main() {
    println!("cargo::rerun-if-changed=shaders");
    println!("cargo::rerun-if-env-changed=DEVKITPRO");
    let is_console = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("horizon");
    let devkitpro = env::var_os("DEVKITPRO").map_or_else(|| "/opt/devkitpro".into(), PathBuf::from);
    let compiler = devkitpro.join("tools/bin/uam");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (name, stage) in SHADERS {
        let output = out_dir.join(name).with_extension("dksh");
        if is_console {
            compile(&compiler, stage, name, &output);
        } else {
            // Nothing else can run them.
            fs::write(output, []).unwrap();
        }
    }
}

fn compile(compiler: &Path, stage: &str, name: &str, output: &Path) {
    let status = Command::new(compiler)
        .arg(format!("--stage={stage}"))
        .arg("--out")
        .arg(output)
        .arg(format!("shaders/{name}.glsl"))
        .status()
        .unwrap_or_else(|error| panic!("cannot run {}: {error}", compiler.display()));
    assert!(status.success(), "{name} has an error");
}
