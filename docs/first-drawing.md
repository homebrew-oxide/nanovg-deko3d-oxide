# First drawing

This page builds a program that draws a box with text, and then adds fonts and images from files. You need the tools from the [README](../README.md#install).

## Create the project

```text
my-drawing/
  .cargo/config.toml
  Cargo.toml
  rust-toolchain.toml
  src/main.rs
```

The [libnx-oxide guide](https://github.com/homebrew-oxide/libnx-oxide/blob/main/docs/getting-started.md) explains the target, packing, icons and running on a console.

`Cargo.toml`:

```toml
[package]
name = "my-drawing"
version = "0.1.0"
edition = "2024"

[dependencies]
deko3d = { git = "https://github.com/homebrew-oxide/deko3d-oxide" }
nanovg = { git = "https://github.com/homebrew-oxide/nanovg-deko3d-oxide" }
nanovg-dk = { git = "https://github.com/homebrew-oxide/nanovg-deko3d-oxide" }
nx = { git = "https://github.com/homebrew-oxide/libnx-oxide" }
nx-display = { git = "https://github.com/homebrew-oxide/libnx-oxide" }

[profile.dev]
panic = "abort"

[profile.release]
panic = "abort"
opt-level = "s"
lto = true
```

`.cargo/config.toml`:

```toml
[alias]
build-switch = "build --target aarch64-nintendo-switch-freestanding -Zbuild-std=core,alloc -Zbuild-std-features=compiler-builtins-mem"
```

`rust-toolchain.toml`:

```toml
[toolchain]
channel = "nightly-2026-12-15"
components = ["rust-src", "rustfmt", "clippy"]
```

## Write the program

The program opens deko3d, clears a picture, draws on it and shows it. `src/main.rs`:

```rust
#![no_std]
#![no_main]

use deko3d::{
    ClearValue, ColorMask, CommandBuffer, CommandList, Device, DeviceConfig, Image, ImageFlags,
    ImageFormat, ImageLayout, ImageLayoutConfig, MEMBLOCK_ALIGNMENT, MemBlock, MemBlockFlags,
    Queue, QueueConfig, QueueFlags, Scissor, Swapchain, Viewport,
};
use nanovg::{Color, Context, Flags, HorizontalAlign, Paint, VerticalAlign};
use nanovg_dk::Renderer;
use nx::app::Services;
use nx::services::nv::{DEFAULT_TRANSFER_MEMORY_SIZE, Driver, ServiceType};
use nx::services::pl::{self, SharedFontType, SharedFonts};
use nx::{Horizon, debug_println};
use nx_display::NativeWindow;

nx::entry!(main);

fn main() {
    if let Err(error) = run() {
        debug_println!("{error}");
    }
}

fn run() -> deko3d::Result<()> {
    let services = Services::open()?;
    let (sm, applet) = (&services.sm, services.applet.as_ref());
    let driver = Driver::open(sm, ServiceType::AUTO, applet, DEFAULT_TRANSFER_MEMORY_SIZE)?;
    let device = Device::new(&driver, DeviceConfig::default())?;
    let config = QueueConfig {
        flags: QueueFlags::GRAPHICS,
        ..QueueConfig::default()
    };
    let mut queue = Queue::new(&device, &config)?;

    // Two images for the screen, and the stencil buffer that the renderer needs.
    let images = [
        new_image(&device, ImageFormat::Rgba8Unorm, ImageFlags::USAGE_PRESENT)?,
        new_image(&device, ImageFormat::Rgba8Unorm, ImageFlags::USAGE_PRESENT)?,
    ];
    let stencil = new_image(&device, ImageFormat::S8, ImageFlags::empty())?;
    let mut commands = CommandBuffer::new(&device);
    let clear = [
        clear(&mut commands, &images[0], &stencil)?,
        clear(&mut commands, &images[1], &stencil)?,
    ];
    let window = NativeWindow::open_default(sm, applet)?;
    let mut swapchain = Swapchain::new(&device, window, &images)?;

    // The system has fonts for every language.
    let fonts = SharedFonts::open(sm, pl::ServiceType::USER)?;
    let font = fonts.read(&fonts.shared_font_by_type(SharedFontType::STANDARD)?)?;
    let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
    if context.create_font_mem("sans", font).is_err() {
        debug_println!("the font has an error");
    }
    let mut renderer = Renderer::new(&device)?;

    debug_println!("running");
    while applet.map_or(Ok(true), |applet| applet.main_loop(|_| ()))? {
        let slot = queue.acquire_image(&mut swapchain)?;
        queue.submit(&clear[slot])?;

        context.begin_frame(1280.0, 720.0, 1.0);
        draw(&mut context);
        renderer.draw(&mut queue, context.end_frame())?;

        queue.present_image(&mut swapchain, slot)?;
    }
    queue.wait_idle()
}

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

fn new_image(
    device: &Device<Horizon>,
    format: ImageFormat,
    flags: ImageFlags,
) -> deko3d::Result<Image<Horizon>> {
    let layout = ImageLayout::new(&ImageLayoutConfig {
        flags: ImageFlags::USAGE_RENDER | ImageFlags::HW_COMPRESSION | flags,
        ..ImageLayoutConfig::new(format, 1280, 720)
    })?;
    let size = (layout.size() as u32).next_multiple_of(MEMBLOCK_ALIGNMENT);
    let flags = MemBlockFlags::default() | MemBlockFlags::IMAGE;
    Image::new(&layout, &MemBlock::new(device, size, flags)?, 0)
}

/// Selects an image and the stencil buffer, and clears both.
fn clear(
    commands: &mut CommandBuffer<Horizon>,
    image: &Image<Horizon>,
    stencil: &Image<Horizon>,
) -> deko3d::Result<CommandList<Horizon>> {
    commands.bind_render_targets(&[&image.view()], Some(&stencil.view()));
    commands.set_viewports(
        0,
        &[Viewport {
            x: 0.0,
            y: 0.0,
            width: 1280.0,
            height: 720.0,
            near: 0.0,
            far: 1.0,
        }],
    );
    commands.set_scissors(
        0,
        &[Scissor {
            x: 0,
            y: 0,
            width: 1280,
            height: 720,
        }],
    );
    commands.clear_color(0, ColorMask::RGBA, ClearValue::Float([0.1, 0.1, 0.15, 1.0]));
    commands.clear_depth_stencil(None, 0xFF, 0);
    commands.finish()
}
```

The renderer draws to the target that is bound to the queue. It needs three things from the program:

- A stencil buffer next to the color, with 0 everywhere. The renderer leaves it that way.
- A viewport and a scissor over the whole picture.
- Every frame of the `Context`, because later frames use the images and glyphs of earlier ones.

## Build and run it

Run this in `my-drawing`:

```sh
# Build the program
cargo build-switch --release

# Pack it for the homebrew menu and emulators
elf2nro target/aarch64-nintendo-switch-freestanding/release/my-drawing my-drawing.nro
```

Open `my-drawing.nro` in the Eden emulator. It shows a box that goes from orange to blue, with "Hello, vectors" in it, until you close it.

## Use your own fonts

`create_font` reads a TrueType or OpenType file from the SD card or from RomFS. A fallback font has the characters that the first one lacks:

```rust
fn load_fonts(context: &mut Context<'_>) -> Option<()> {
    let text = context.create_font("sans", "sdmc:/fonts/text.ttf")?;
    let emoji = context.create_font("emoji", "sdmc:/fonts/emoji.ttf")?;
    context.add_fallback_font_id(text, emoji);
    Some(())
}
```

Text in a font that does not exist is not drawn.

## Draw images

An image is a paint, so it fills any shape. Load it once, outside of the loop. deko3d has types with the same names, so this code names the crate:

```rust
fn load_photo(context: &mut Context<'_>) -> Option<nanovg::ImageId> {
    context.create_image("sdmc:/photo.jpg", nanovg::ImageFlags::empty())
}

fn draw_photo(context: &mut Context<'_>, photo: nanovg::ImageId) {
    context.begin_path();
    context.circle(200.0, 200.0, 100.0);
    context.fill_paint(Paint::image_pattern(
        100.0, 100.0, 200.0, 200.0, 0.0, photo, 1.0,
    ));
    context.fill();
}
```

`create_image_rgba` takes pixels, and `create_image_mem` takes a file in memory. `delete_image` frees an image. Call it after the last frame that shows the image.

## Draw on a computer

With the feature `software`, the crate `nanovg` has a `Picture` that takes the same frames as the GPU. A test can look at its pixels. In a program for the computer, depend on `nanovg = { git = "https://github.com/homebrew-oxide/nanovg-deko3d-oxide", features = ["software"] }`:

```rust
use nanovg::{Color, Context, Flags, Picture};

fn main() {
    let mut context = Context::new(Flags::ANTIALIAS);
    context.begin_frame(64.0, 64.0, 1.0);
    context.circle(32.0, 32.0, 20.0);
    context.fill_color(Color::rgb(255, 160, 0));
    context.fill();

    let mut picture = Picture::new(64, 64);
    picture.draw(context.end_frame());
    assert_eq!(picture.pixel(32, 32), [255, 160, 0, 255]);
}
```

The demo does this too. It takes a folder with `fonts/Roboto-Regular.ttf` and writes `demo.ppm`. In a clone of the library:

```sh
cargo run --release -p demo -- <folder>
```

## Next steps

- [Differences from nanovg-deko3d](differences.md) lists the names of the C functions.
- `cargo doc --open -p nanovg` shows every method.
