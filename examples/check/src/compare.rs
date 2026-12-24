// SPDX-License-Identifier: Zlib

//! Draws and compares the pictures.

use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

use deko3d::{
    Barrier, BlitFlags, CommandBuffer, Device, DeviceConfig, ImageRect, InvalidateFlags,
    MEMBLOCK_ALIGNMENT, MemBlock, MemBlockFlags, Queue, QueueConfig, QueueFlags,
};
use nanovg::{Context, Flags, Picture};
use nanovg_dk::Renderer;
use nx::app::Services;
use nx::services::nv::{DEFAULT_TRANSFER_MEMORY_SIZE, Driver, ServiceType};
use nx::services::pl::{self, SharedFontType, SharedFonts};
use nx::{Horizon, debug_println, fs};

use crate::scene::Scene;
use crate::screen::{HEIGHT, Screen, WIDTH};
use crate::shapes::{self, Images};

const PIXEL_COUNT: usize = (WIDTH * HEIGHT) as usize;
const SIZE: [f32; 2] = [WIDTH as f32, HEIGHT as f32];

nx::entry!(main);

fn main() -> nx::Result<()> {
    let services = Services::open()?;
    match run(&services) {
        Ok(true) => debug_println!("check: ok"),
        Ok(false) => debug_println!("check: FAILED"),
        Err(error) => debug_println!("check: {error}"),
    }
    Ok(())
}

fn run(services: &Services) -> deko3d::Result<bool> {
    let (sm, applet) = (&services.sm, services.applet.as_ref());
    let driver = Driver::open(sm, ServiceType::AUTO, applet, DEFAULT_TRANSFER_MEMORY_SIZE)?;
    let device = Device::new(&driver, DeviceConfig::default())?;
    let config = QueueConfig {
        flags: QueueFlags::GRAPHICS,
        ..QueueConfig::default()
    };
    let mut queue = Queue::new(&device, &config)?;
    let screen = Screen::new(&device)?;
    let fonts = SharedFonts::open(sm, pl::ServiceType::USER)?;
    let font = fonts.read(&fonts.shared_font_by_type(SharedFontType::STANDARD)?)?;

    let mut is_ok = true;
    for (name, flags) in [
        ("smooth-stencil", Flags::ANTIALIAS | Flags::STENCIL_STROKES),
        ("smooth", Flags::ANTIALIAS),
        ("stencil", Flags::STENCIL_STROKES),
        ("plain", Flags::empty()),
    ] {
        let mut context = Context::new(flags);
        let mut renderer = Renderer::new(&device)?;
        let scene = Scene::new(&mut context, |_| None, &font);
        let images = Images::new(&mut context);
        let mut software = Picture::new(WIDTH as usize, HEIGHT as usize);
        // The second frame also shows if the first one left something in the stencil buffer.
        for part in ["scene", "shapes"] {
            context.begin_frame(SIZE[0], SIZE[1], 1.0);
            if part == "scene" {
                scene.draw(&mut context, SIZE, [900.0, 60.0], 8.0, false);
            } else {
                shapes::draw(&mut context, &images);
            }
            let frame = context.end_frame();

            queue.submit(&screen.start[0])?;
            renderer.draw(&mut queue, frame)?;
            let pixels = read(&mut queue, &screen)?;
            software.clear([51, 77, 77, 255]);
            software.draw(frame);

            let name = format!("{part}-{name}");
            is_ok &= compare(&name, &pixels, software.pixels());
            save(&format!("sdmc:/nanovg-{name}.rgba"), &pixels);
        }
    }
    queue.wait_idle()?;
    Ok(is_ok)
}

/// Copies the picture when the commands in the queue are done.
fn read(queue: &mut Queue<Horizon>, screen: &Screen) -> deko3d::Result<Vec<[u8; 4]>> {
    let size = (PIXEL_COUNT * 4) as u32;
    let block = MemBlock::new(
        queue.device(),
        size.next_multiple_of(MEMBLOCK_ALIGNMENT),
        MemBlockFlags::default(),
    )?;
    let mut commands = CommandBuffer::new(queue.device());
    commands.barrier(Barrier::Full, InvalidateFlags::empty());
    commands.copy_image_to_buffer(
        &screen.images[0].view(),
        &ImageRect::new(WIDTH, HEIGHT),
        &(&block.whole()).into(),
        BlitFlags::empty(),
    );
    queue.submit(&commands.finish()?)?;
    queue.wait_idle()?;
    let mut pixels = vec![[0; 4]; PIXEL_COUNT];
    block.read(0, pixels.as_flattened_mut())?;
    Ok(pixels)
}

/// The GPU rounds in its own way, so that single pixels at an edge can be different.
fn compare(name: &str, pixels: &[[u8; 4]], expected: &[[u8; 4]]) -> bool {
    /// Differences up to this are not visible.
    const TOLERANCE: u8 = 8;
    const MAX_COUNT: usize = PIXEL_COUNT / 1000;
    let differences = pixels.iter().zip(expected).map(|(pixel, expected)| {
        let channels = pixel.iter().zip(expected);
        channels.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
    });
    let count = differences
        .filter(|&difference| difference > TOLERANCE)
        .count();
    let is_ok = count <= MAX_COUNT;
    let result = if is_ok { "ok" } else { "WRONG" };
    debug_println!("check {name}: {result}, {count} pixels are different");
    is_ok
}

/// Writes width and height as 32-bit numbers, and then the rows from the lowest to the highest.
fn save(path: &str, pixels: &[[u8; 4]]) {
    let mut contents = Vec::with_capacity(8 + PIXEL_COUNT * 4);
    contents.extend(WIDTH.to_le_bytes());
    contents.extend(HEIGHT.to_le_bytes());
    let rows = pixels.as_chunks::<{ WIDTH as usize }>().0.iter();
    rows.rev()
        .for_each(|row| contents.extend_from_slice(row.as_flattened()));
    if let Err(error) = fs::write(path, &contents) {
        debug_println!("cannot write {path}: {error}");
    }
}
