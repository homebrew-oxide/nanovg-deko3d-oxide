# nanovg-deko3d-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

nanovg-deko3d-oxide draws vector graphics and text for Nintendo Switch homebrew, a Rust rewrite of [nanovg-deko3d](https://github.com/Adubbz/nanovg-deko3d) and not a binding to it.

[Features](#supported-features) · [Install](#install) · [Quick start](#quick-start) · [Documentation](#documentation)

## Supported features

| Area | What is there |
|---|---|
| Paths | Lines, curves, arcs, rectangles, ellipses, holes (`nanovg`) |
| Strokes | Any width, three caps and three joins, transparent lines without darker crossings |
| Paints | Colors, linear, radial and box gradients, image patterns |
| State | Transforms, scissor, alpha, composite operations and blend factors |
| Text | TrueType and OpenType fonts, fallback fonts, alignment, line breaks, blur, measuring (`fontstash`) |
| Images | PNG, JPEG, BMP, GIF, PSD, PIC, PNM, HDR and TGA files, or RGBA pixels (`stb-image`) |
| Renderers | The GPU with deko3d (`nanovg-dk`), or memory without a GPU (`Picture` in `nanovg`) |
| Programs | Main loop, memory pools, images in GPU memory (`dk-framework`) |

## Install

You need:

- [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the nightly toolchain that the project names.
- `elf2nro` from [switch-tools-oxide](https://github.com/homebrew-oxide/switch-tools-oxide). devkitPro is not needed, and the build compiles the shaders with the library of [uam-oxide](https://github.com/homebrew-oxide/uam-oxide).

```sh
# The build tools, into ~/.cargo/bin
cargo install --locked --git https://github.com/homebrew-oxide/switch-tools-oxide switch-tools
```

The crates are not on crates.io. A program takes them from GitHub, together with [deko3d-oxide](https://github.com/homebrew-oxide/deko3d-oxide) and [libnx-oxide](https://github.com/homebrew-oxide/libnx-oxide):

```toml
[dependencies]
deko3d = { git = "https://github.com/homebrew-oxide/deko3d-oxide" }
nanovg = { git = "https://github.com/homebrew-oxide/nanovg-deko3d-oxide" }
nanovg-dk = { git = "https://github.com/homebrew-oxide/nanovg-deko3d-oxide" }
nx = { git = "https://github.com/homebrew-oxide/libnx-oxide" }
nx-display = { git = "https://github.com/homebrew-oxide/libnx-oxide" }
```

Write them without a branch or revision, so that Cargo builds one copy of each.

## Quick start

A `Context` collects what you draw between `begin_frame` and `end_frame`:

```rust
fn draw(context: &mut Context<'_>) {
    let [orange, blue] = [Color::rgb(255, 160, 0), Color::rgb(0, 96, 192)];
    context.begin_path();
    context.rounded_rect(340.0, 260.0, 600.0, 200.0, 24.0);
    context.fill_paint(Paint::linear_gradient(
        [340.0, 260.0],
        [940.0, 460.0],
        orange,
        blue,
    ));
    context.fill();
    context.stroke_color(Color::rgb(255, 255, 255));
    context.stroke_width(4.0);
    context.stroke();

    context.font_face("sans");
    context.font_size(64.0);
    context.text_align((HorizontalAlign::Center, VerticalAlign::Middle));
    context.fill_color(Color::rgb(255, 255, 255));
    context.text(640.0, 360.0, "Hello, vectors");
}
```

[First drawing](docs/first-drawing.md) has the complete program around this function. To see more, build the demo:

```sh
# Get the library with its examples
git clone https://github.com/homebrew-oxide/nanovg-deko3d-oxide
cd nanovg-deko3d-oxide

# Build the demo
cargo build-switch --release -p demo

# Pack it for the homebrew menu and emulators
elf2nro target/aarch64-nintendo-switch-freestanding/release/demo demo.nro
```

Open `demo.nro` in the [Eden](https://eden-emu.dev/) emulator. Plus ends it.

The library is tested in the Eden emulator and has not run on a real console.

## Options

| Option | Use it to |
|---|---|
| `Flags::ANTIALIAS` | Get smooth edges |
| `Flags::STENCIL_STROKES` | Draw transparent strokes that cross themselves in one color |
| Feature `software` of `nanovg` | Draw into memory, for tests and on a computer |

## Documentation

| Guide | Contents |
|---|---|
| [Docs index](docs/README.md) | Every guide |
| [First drawing](docs/first-drawing.md) | A complete program, fonts, images, drawing on a computer |
| [Differences from nanovg-deko3d](docs/differences.md) | What to write instead of the C calls |
| [Architecture](docs/architecture.md) | Crates, tests |

## Development

```sh
cargo test
```

The tests run on your computer and need no console.

## Built with

- **Rust** nightly with `build-std`, **deko3d-oxide** for the GPU, **libnx-oxide** for the system, **ttf-parser** for font files, **bitflags**, **bytemuck** and **libm**.

## Contributing

Issues are welcome, and so are changes with a test. Run `cargo test` first. Commit subjects follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[Zlib](LICENSE), the license of nanovg-deko3d. The crates `stb-truetype` and `stb-image` are [MIT](crates/stb-image/LICENSE). [NOTICE](NOTICE) names the upstream version.

## Acknowledgments

The design and behavior come from [NanoVG](https://github.com/memononen/nanovg) and fontstash by Mikko Mononen, [nanovg-deko3d](https://github.com/Adubbz/nanovg-deko3d) by Adubbz, the deko3d framework by fincs, and [stb](https://github.com/nothings/stb) by Sean Barrett.
