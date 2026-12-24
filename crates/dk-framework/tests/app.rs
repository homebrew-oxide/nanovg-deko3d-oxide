// SPDX-License-Identifier: Zlib
// Copyright (C) 2020 fincs

//! The main loop with a system that only answers.

use std::time::Duration;

use dk_framework::{Application, framebuffer_size, run};
use nx_mock::{Answer, Mock};
use nx_services::applet::{Applet, AppletType, FocusState, Message, OperationMode, Options};
use nx_services::{ServiceManager, SystemVersion};
use nx_sf::ResultCode;

/// The counter of the console.
const TICKS_PER_SECOND: u64 = 19_200_000;

#[derive(Debug, PartialEq)]
enum Event {
    Focus(FocusState),
    Mode(OperationMode),
    Frame(Duration),
}

/// Stops after some frames. Every frame takes a second.
struct App {
    mock: Mock,
    seconds: u64,
    frames: usize,
    events: Vec<Event>,
}

impl App {
    fn pass_second(&mut self) {
        self.seconds += 1;
        self.mock.set_ticks(self.seconds * TICKS_PER_SECOND);
    }
}

impl Application for App {
    type Error = ResultCode;

    fn on_focus_state(&mut self, state: FocusState) -> Result<(), ResultCode> {
        self.pass_second();
        self.events.push(Event::Focus(state));
        Ok(())
    }

    fn on_operation_mode(&mut self, mode: OperationMode) -> Result<(), ResultCode> {
        self.events.push(Event::Mode(mode));
        Ok(())
    }

    fn on_frame(&mut self, time: Duration) -> Result<bool, ResultCode> {
        self.pass_second();
        self.events.push(Event::Frame(time));
        self.frames -= 1;
        Ok(self.frames > 0)
    }
}

/// Runs the program with messages, and with what the system says about each of them.
fn events(frames: usize, messages: &[(Message, u32)]) -> Vec<Event> {
    let mock = Mock::new();
    mock.set_counter(1);
    let version = SystemVersion::new(20, 0, 0);
    let sm = ServiceManager::connect(mock.clone(), version).unwrap();
    let applet = Applet::open(&sm, &Options::new(AppletType::APPLICATION)).unwrap();
    // Locks the exit and sets how the focus is handled.
    for _ in 0..3 {
        mock.reply(Answer::new().object(1));
    }
    for &(message, state) in messages {
        mock.reply(Answer::new().object(1).data(&message.0.to_le_bytes()));
        if message != Message::EXIT_REQUEST {
            mock.reply(Answer::new().object(1).data(&state.to_le_bytes()));
        }
        if message == Message::FOCUS_STATE_CHANGED {
            for _ in 0..2 {
                mock.reply(Answer::new().object(1));
            }
        }
    }
    let mut app = App {
        mock: mock.clone(),
        seconds: 0,
        frames,
        events: vec![],
    };
    mock.set_ticks(0);
    run(&mock, &applet, &mut app).unwrap();
    app.events
}

const fn second(count: u64) -> Event {
    Event::Frame(Duration::from_secs(count))
}

#[test]
fn a_program_can_stop() {
    let events = events(1, &[(Message::RESUME, 0)]);
    assert_eq!(events, [Event::Mode(OperationMode::CONSOLE), second(0)]);
}

#[test]
fn the_system_can_stop_a_program() {
    let messages = [
        (Message::OPERATION_MODE_CHANGED, OperationMode::HANDHELD.0),
        (Message::EXIT_REQUEST, 0),
    ];
    let expected = [
        Event::Mode(OperationMode::CONSOLE),
        Event::Mode(OperationMode::HANDHELD),
        second(0),
    ];
    assert_eq!(events(9, &messages), expected);
}

#[test]
fn the_time_stands_still_without_the_focus() {
    let messages = [
        (Message::FOCUS_STATE_CHANGED, FocusState::BACKGROUND.0),
        (Message::FOCUS_STATE_CHANGED, FocusState::IN_FOCUS.0),
        (Message::EXIT_REQUEST, 0),
    ];
    let expected = [
        Event::Mode(OperationMode::CONSOLE),
        Event::Focus(FocusState::BACKGROUND),
        Event::Focus(FocusState::IN_FOCUS),
        second(1),
    ];
    assert_eq!(events(9, &messages), expected);
}

#[test]
fn the_dock_has_a_larger_screen() {
    assert_eq!(framebuffer_size(OperationMode::HANDHELD), [1280, 720]);
    assert_eq!(framebuffer_size(OperationMode::CONSOLE), [1920, 1080]);
}
