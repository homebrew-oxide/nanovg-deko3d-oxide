// SPDX-License-Identifier: Zlib
// Copyright (C) 2018-2020 fincs

//! Compiles the shaders with the compiler of uam-oxide.

use std::path::PathBuf;
use std::{env, fs};

use uam::Stage;

const SHADERS: [(&str, Stage); 3] = [
    ("fill_vsh", Stage::Vertex),
    ("fill_aa_fsh", Stage::Fragment),
    ("fill_fsh", Stage::Fragment),
];

fn main() {
    println!("cargo::rerun-if-changed=shaders");
    let is_console = env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("horizon");
    let out_dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    for (name, stage) in SHADERS {
        // Nothing else can run them.
        let dksh = if is_console {
            compile(name, stage)
        } else {
            Vec::new()
        };
        fs::write(out_dir.join(name).with_extension("dksh"), dksh).unwrap();
    }
}

fn compile(name: &str, stage: Stage) -> Vec<u8> {
    let source = fs::read(format!("shaders/{name}.glsl")).unwrap();
    let shader = uam::compile(&source, stage)
        .unwrap_or_else(|error| panic!("{name} has an error:\n{error}"));
    eprint!("{}", shader.warnings());
    shader.dksh()
}
