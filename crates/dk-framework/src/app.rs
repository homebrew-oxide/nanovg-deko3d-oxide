// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! The main loop.

use core::time::Duration;

use nx_services::applet::{Applet, FocusHandlingMode, FocusState, HookType, OperationMode};
use nx_sf::{Kernel, ResultCode};

/// A program with a main loop.
#[doc(alias = "CApplication")]
pub trait Application {
    type Error: From<ResultCode>;

    /// The user went to the home menu, for example, or came back.
    #[doc(alias = "onFocusState")]
    fn on_focus_state(&mut self, _state: FocusState) -> Result<(), Self::Error> {
        Ok(())
    }

    /// The console went into its dock or out of it. This is also called once at the start.
    #[doc(alias = "onOperationMode")]
    fn on_operation_mode(&mut self, _mode: OperationMode) -> Result<(), Self::Error> {
        Ok(())
    }

    /// Draws a frame. `time` is how long the program has been in focus. Returns `false` to stop.
    #[doc(alias = "onFrame")]
    fn on_frame(&mut self, time: Duration) -> Result<bool, Self::Error>;
}

/// The width and height of the screen.
#[doc(alias = "chooseFramebufferSize")]
pub fn framebuffer_size(mode: OperationMode) -> [u32; 2] {
    if mode == OperationMode::CONSOLE {
        [1920, 1080]
    } else {
        [1280, 720]
    }
}

/// Lets the program clean up before the system ends it, and lets it run without the focus.
struct Settings<'a, K: Kernel>(&'a Applet<K>);

impl<'a, K: Kernel> Settings<'a, K> {
    fn new(applet: &'a Applet<K>) -> Self {
        // Only applications can do this. Other programs keep running without it.
        let _ = applet.self_controller().lock_exit();
        let _ = applet.set_focus_handling_mode(FocusHandlingMode::NO_SUSPEND);
        Self(applet)
    }

    fn set_focused(&self, is_focused: bool) {
        let mode = if is_focused {
            FocusHandlingMode::NO_SUSPEND
        } else {
            FocusHandlingMode::SUSPEND_HOME_SLEEP_NOTIFY
        };
        let _ = self.0.set_focus_handling_mode(mode);
    }
}

impl<K: Kernel> Drop for Settings<'_, K> {
    fn drop(&mut self) {
        let mode = FocusHandlingMode::SUSPEND_HOME_SLEEP;
        let _ = self.0.set_focus_handling_mode(mode);
        let _ = self.0.self_controller().unlock_exit();
    }
}

/// The time without the parts where the program was not in focus.
struct Clock<'a, K: Kernel> {
    kernel: &'a K,
    start: u64,
    paused_at: Option<u64>,
}

impl<K: Kernel> Clock<'_, K> {
    fn pause(&mut self) {
        self.paused_at = Some(self.kernel.system_tick());
    }

    fn resume(&mut self) {
        if let Some(paused_at) = self.paused_at.take() {
            self.start += self.kernel.system_tick() - paused_at;
        }
    }

    fn time(&self) -> Duration {
        /// The counter has 19.2 MHz, so 12 ticks are 625 nanoseconds.
        const fn nanoseconds(ticks: u64) -> u64 {
            (ticks as u128 * 625 / 12) as u64
        }
        Duration::from_nanos(nanoseconds(self.kernel.system_tick() - self.start))
    }
}

/// Runs a program until it wants to stop, or the system wants to close it.
///
/// Without the focus there are no frames, and the time stands still.
pub fn run<K: Kernel, A: Application>(
    kernel: &K,
    applet: &Applet<K>,
    app: &mut A,
) -> Result<(), A::Error> {
    let settings = Settings::new(applet);
    let mut clock = Clock {
        kernel,
        start: kernel.system_tick(),
        paused_at: None,
    };
    let mut is_focused = applet.focus_state() == FocusState::IN_FOCUS;
    if !is_focused {
        clock.pause();
    }
    app.on_operation_mode(applet.operation_mode())?;

    loop {
        if !is_focused {
            let _ = applet.message_event().wait(None);
        }
        let mut hook = None;
        if !applet.main_loop(|event| hook = Some(event))? {
            return Ok(());
        }
        match hook {
            Some(HookType::ON_FOCUS_STATE) => {
                let state = applet.focus_state();
                app.on_focus_state(state)?;
                let was_focused = is_focused;
                is_focused = state == FocusState::IN_FOCUS;
                if is_focused != was_focused {
                    settings.set_focused(is_focused);
                    if is_focused {
                        clock.resume();
                    } else {
                        clock.pause();
                    }
                }
            }
            Some(HookType::ON_OPERATION_MODE) => app.on_operation_mode(applet.operation_mode())?,
            _ => {}
        }
        if is_focused && !app.on_frame(clock.time())? {
            return Ok(());
        }
    }
}
