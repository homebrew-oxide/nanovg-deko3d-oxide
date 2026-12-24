// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! A graph of the frames per second.

use alloc::format;
use alloc::string::String;

use nanovg::{Color, Context, HorizontalAlign, VerticalAlign};

const HISTORY: usize = 100;

pub struct Graph {
    name: String,
    /// In seconds.
    times: [f32; HISTORY],
    head: usize,
}

impl Graph {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            times: [0.0; HISTORY],
            head: 0,
        }
    }

    pub fn push(&mut self, time: f32) {
        self.head = (self.head + 1) % HISTORY;
        self.times[self.head] = time;
    }

    pub fn draw(&self, vg: &mut Context<'_>, [x, y]: [f32; 2]) {
        const MAX: f32 = 80.0;
        let (w, h) = (200.0, 35.0);
        let average = self.times.iter().sum::<f32>() / HISTORY as f32;

        vg.begin_path();
        vg.rect(x, y, w, h);
        vg.fill_color(Color::rgba(0, 0, 0, 128));
        vg.fill();

        vg.begin_path();
        vg.move_to(x, y + h);
        let (newer, older) = self.times.split_at(self.head);
        for (index, time) in older.iter().chain(newer).enumerate() {
            let rate = (1.0 / (0.00001 + time)).min(MAX);
            let x = x + index as f32 / (HISTORY - 1) as f32 * w;
            vg.line_to(x, y + h - rate / MAX * h);
        }
        vg.line_to(x + w, y + h);
        vg.fill_color(Color::rgba(255, 192, 0, 128));
        vg.fill();

        vg.font_face("sans");
        vg.font_size(12.0);
        vg.text_align(VerticalAlign::Top);
        vg.fill_color(Color::rgba(240, 240, 240, 192));
        vg.text(x + 3.0, y + 3.0, &self.name);

        vg.font_size(15.0);
        vg.text_align((HorizontalAlign::Right, VerticalAlign::Top));
        vg.fill_color(Color::rgba(240, 240, 240, 255));
        vg.text(x + w - 3.0, y + 3.0, &format!("{:.2} FPS", 1.0 / average));

        vg.font_size(13.0);
        vg.text_align(HorizontalAlign::Right);
        vg.fill_color(Color::rgba(240, 240, 240, 160));
        let milliseconds = average * 1000.0;
        vg.text(x + w - 3.0, y + h - 3.0, &format!("{milliseconds:.2} ms"));
    }
}
