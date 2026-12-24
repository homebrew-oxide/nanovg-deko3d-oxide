# Architecture

This page is for contributors.

## Crates

| Crate | Contents | Original |
|---|---|---|
| `nanovg` | `Context`, paints, paths, text, and `Frame`, the list of what to draw | NanoVG |
| `nanovg-dk` | `Renderer`, which draws a `Frame` with deko3d, and the shaders | The renderer of nanovg-deko3d |
| `dk-framework` | Main loop, memory pools, images in GPU memory | The deko3d framework |
| `fontstash` | Glyphs in a texture, and the position of each glyph of a text | fontstash |
| `stb-truetype` | Outlines and pixels of glyphs, on top of `ttf-parser` | stb_truetype |
| `stb-image` | Image files to pixels | stb_image |

`nanovg` knows nothing about the GPU. `Context::end_frame` returns a `Frame` with vertices, calls and changes of images. `nanovg_dk::Renderer` and `nanovg::Picture` both take it, so another renderer only has to read a `Frame`.

`nanovg-dk` and `dk-framework` are generic over the kernel, so they also build and run on a computer. `build.rs` of `nanovg-dk` compiles the GLSL shaders with the compiler of [uam-oxide](https://github.com/homebrew-oxide/uam-oxide) when the target is the console, and the program contains the result.

## Unsafe code

All crates forbid `unsafe`, except `nanovg-dk`. It denies it and allows it in one function, which loads the shaders. deko3d cannot check what a shader reads, and these only read what the renderer binds.

## Tests

```sh
cargo test
```

The tests run on a computer. Those of `nanovg` draw into a `Picture` and look at the pixels.

The example `check` draws the same frames with the GPU and in software, and prints how many pixels are different. It writes the pictures of the GPU to the SD card:

```sh
cargo build-switch --release -p check
elf2nro target/aarch64-nintendo-switch-freestanding/release/check check.nro
```

A renderer that works ends with `check: ok` in the debug output.
