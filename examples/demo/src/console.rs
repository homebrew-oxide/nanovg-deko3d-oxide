// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! The program for the console.

use alloc::format;
use alloc::vec::Vec;
use core::time::Duration;

use deko3d::{Device, DeviceConfig, Queue, QueueConfig, QueueFlags, Swapchain};
use dk_framework::Application;
use nanovg::{Context, Flags};
use nanovg_dk::Renderer;
use nx::app::Services;
use nx::pad::{self, Pad};
use nx::services::hid::{Hid, NpadButton, NpadStyleTag, TouchScreenState};
use nx::services::nv::{DEFAULT_TRANSFER_MEMORY_SIZE, Driver, ServiceType};
use nx::services::pl::{self, SharedFontType, SharedFonts};
use nx::sf::result::LibnxError;
use nx::{Horizon, debug_println, fs};
use nx_display::NativeWindow;

use crate::perf::Graph;
use crate::scene::Scene;
use crate::screen::{HEIGHT, Screen, WIDTH};

nx::entry!(main);

fn main() -> nx::Result<()> {
    let services = Services::open()?;
    if let Err(error) = run(&services) {
        debug_println!("{error}");
    }
    Ok(())
}

fn run(services: &Services) -> deko3d::Result<()> {
    let sm = &services.sm;
    let (Some(applet), Some(hid)) = (&services.applet, &services.hid) else {
        return Err(LibnxError::NotInitialized.code().into());
    };
    pad::configure_input(hid, 1, NpadStyleTag::NPAD_STANDARD)?;
    hid.initialize_touch_screen()?;

    let driver = Driver::open(
        sm,
        ServiceType::AUTO,
        Some(applet),
        DEFAULT_TRANSFER_MEMORY_SIZE,
    )?;
    let device = Device::new(&driver, DeviceConfig::default())?;
    let config = QueueConfig {
        flags: QueueFlags::GRAPHICS,
        ..QueueConfig::default()
    };
    let queue = Queue::new(&device, &config)?;
    let screen = Screen::new(&device)?;
    let window = NativeWindow::open_default(sm, Some(applet))?;
    let swapchain = Swapchain::new(&device, window, &screen.images)?;

    // The program works without files, they only replace the font and the pictures.
    let has_files = fs::mount_own_romfs(&services.fs, "romfs", None).is_ok();
    let read = |path: &str| has_files.then(|| fs::read(&format!("romfs:/{path}")).ok())?;
    let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
    let scene = Scene::new(&mut context, read, &shared_font(services)?);
    let mut demo = Demo {
        renderer: Renderer::new(&device)?,
        queue,
        screen,
        swapchain,
        context,
        scene,
        graph: Graph::new("Frame Time"),
        time: Duration::ZERO,
        hid,
        pad: Pad::default(),
        pointer: [0.0; 2],
    };
    debug_println!("demo: press Plus to stop");
    dk_framework::run(&Horizon, applet, &mut demo)?;
    demo.queue.wait_idle()
}

fn shared_font(services: &Services) -> nx::Result<Vec<u8>> {
    let fonts = SharedFonts::open(&services.sm, pl::ServiceType::USER)?;
    fonts.read(&fonts.shared_font_by_type(SharedFontType::STANDARD)?)
}

struct Demo<'a> {
    // The images of the screen are in use until the swapchain is gone.
    swapchain: Swapchain<Horizon>,
    queue: Queue<Horizon>,
    screen: Screen,
    renderer: Renderer<Horizon>,
    context: Context<'static>,
    scene: Scene,
    graph: Graph,
    /// Of the last frame.
    time: Duration,
    hid: &'a Hid<Horizon>,
    pad: Pad,
    pointer: [f32; 2],
}

impl Application for Demo<'_> {
    type Error = deko3d::Error;

    fn on_frame(&mut self, time: Duration) -> deko3d::Result<bool> {
        self.pad.update(self.hid);
        if self.pad.buttons_down().contains(NpadButton::PLUS) {
            return Ok(false);
        }
        let is_large = self.pad.buttons().contains(NpadButton::MINUS);
        let mut touch = [TouchScreenState::default()];
        self.hid.touch_screen_states(&mut touch);
        if touch[0].count > 0 {
            let finger = touch[0].touches[0];
            self.pointer = [finger.x as f32, finger.y as f32];
        }

        self.graph.push((time - self.time).as_secs_f32());
        self.time = time;

        let slot = self.queue.acquire_image(&mut self.swapchain)?;
        self.queue.submit(&self.screen.start[slot])?;
        let size = [WIDTH as f32, HEIGHT as f32];
        self.context.begin_frame(size[0], size[1], 1.0);
        let time = time.as_secs_f32();
        self.scene
            .draw(&mut self.context, size, self.pointer, time, is_large);
        self.graph.draw(&mut self.context, [5.0, 5.0]);
        self.renderer
            .draw(&mut self.queue, self.context.end_frame())?;
        self.queue.present_image(&mut self.swapchain, slot)?;
        Ok(true)
    }
}
