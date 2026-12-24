// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Draws widgets, a graph, pictures and text.
//!
//! On the console, Plus ends the program, and the widgets are large while Minus is held. The eyes
//! look at the last touch. On a computer, it writes one frame to `demo.ppm`.

#![cfg_attr(target_os = "horizon", no_std, no_main)]

extern crate alloc;

#[cfg(target_os = "horizon")]
mod console;
#[cfg(target_os = "horizon")]
mod perf;
#[path = "../../common/scene.rs"]
mod scene;
#[cfg(target_os = "horizon")]
#[path = "../../common/screen.rs"]
mod screen;

#[cfg(not(target_os = "horizon"))]
fn main() -> std::io::Result<()> {
    use std::io::Write;
    use std::path::PathBuf;
    use std::{env, fs, process};

    let Some(folder) = env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: demo <folder with fonts/Roboto-Regular.ttf>");
        process::exit(2);
    };
    let (width, height) = (1280, 720);
    let mut context = nanovg::Context::new(nanovg::Flags::all());
    let font = fs::read(folder.join("fonts/Roboto-Regular.ttf"))?;
    let read = |path: &str| fs::read(folder.join(path)).ok();
    let scene = scene::Scene::new(&mut context, read, &font);

    let size = [width as f32, height as f32];
    context.begin_frame(size[0], size[1], 1.0);
    scene.draw(&mut context, size, [900.0, 60.0], 8.0, false);
    let mut picture = nanovg::Picture::new(width, height);
    picture.clear([51, 77, 77, 255]);
    picture.draw(context.end_frame());

    let mut file = fs::File::create("demo.ppm")?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    let colors: Vec<u8> = picture
        .pixels()
        .iter()
        .flat_map(|&[r, g, b, _]| [r, g, b])
        .collect();
    file.write_all(&colors)
}
