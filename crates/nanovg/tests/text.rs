// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

//! Where text goes, how it breaks into lines, and the images with its glyphs.
//!
//! The em square of the font has 1000 units. A line has an ascent of 900 units with the gap, and a
//! descent of 200, and the size of a font is the height of both. So a unit is a hundredth of a
//! pixel at the size of 11.

use std::ops::Range;

use nanovg::{
    Align, Color, Context, Flags, Frame, HorizontalAlign, ImageUpdate, Paint, Picture, TextRow,
    VerticalAlign,
};

fn context() -> Context<'static> {
    let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
    context
        .create_font_mem("test", stb_truetype::test_font())
        .unwrap();
    context.begin_frame(640.0, 480.0, 1.0);
    context.font_face("test");
    context.fill_color(Color::rgb(255, 255, 255));
    context.text_align(VerticalAlign::Top);
    context
}

/// Left, top, right and bottom of all glyphs.
fn quads(frame: &Frame) -> Vec<[f32; 4]> {
    let glyphs = frame.vertices.as_chunks::<6>().0;
    glyphs
        .iter()
        .map(|glyph| [glyph[0].x, glyph[0].y, glyph[1].x, glyph[1].y])
        .collect()
}

/// The sizes of the new images.
fn created(frame: &Frame) -> Vec<[u32; 2]> {
    let updates = frame.images.iter();
    updates
        .filter_map(|update| match *update {
            ImageUpdate::Create { info, .. } => Some([info.width, info.height]),
            _ => None,
        })
        .collect()
}

fn rows(width: f32, text: &str) -> Vec<TextRow<'_>> {
    let mut context = context();
    context.font_size(11.0);
    let mut buffer = [TextRow::default(); 8];
    context.text_break_lines(text, width, &mut buffer).to_vec()
}

fn lines(width: f32, text: &str) -> Vec<&str> {
    rows(width, text).iter().map(|row| row.text).collect()
}

fn width(size: f32, text: &str) -> f32 {
    let mut context = context();
    context.font_size(size);
    context.text_bounds(0.0, 0.0, text).advance
}

#[test]
fn a_text_is_as_wide_as_its_glyphs() {
    let sum: f32 = "Vector graphics"
        .chars()
        .map(|character| width(22.0, &character.to_string()))
        .sum();
    assert_eq!(width(22.0, "Vector graphics"), sum);
    assert_eq!(width(22.0, ""), 0.0);
    let pair = width(22.0, "A") + width(22.0, "V");
    assert_eq!(width(22.0, "VA"), pair);
    // There is kerning.
    assert!(width(22.0, "AV") < pair);

    let mut context = context();
    context.font_size(22.0);
    // It is only between glyphs.
    context.text_letter_spacing(3.0);
    assert_eq!(context.text_bounds(0.0, 0.0, "VA").advance, pair + 3.0);
    // Measuring needs no image and draws nothing.
    let frame = context.end_frame();
    assert!(frame.vertices.is_empty() && frame.calls.is_empty());
}

#[test]
fn text_is_next_to_its_position() {
    let draw = |horizontal, vertical| {
        let mut context = context();
        context.font_size(22.0);
        context.text_align(Align {
            horizontal,
            vertical,
        });
        let end = context.text(100.0, 50.0, "AA");
        (quads(context.end_frame()), end)
    };
    let width = width(22.0, "AA");
    let (left, end) = draw(HorizontalAlign::Left, VerticalAlign::Top);
    assert_eq!(left.len(), 2);
    assert_eq!(end, 100.0 + width);
    let (center, end) = draw(HorizontalAlign::Center, VerticalAlign::Top);
    assert_eq!(end, 100.0 + width / 2.0);
    assert!((left[0][0] - center[0][0] - width / 2.0).abs() <= 1.0);
    let (right, end) = draw(HorizontalAlign::Right, VerticalAlign::Top);
    assert_eq!(end, 100.0);
    assert!((left[0][0] - right[0][0] - width).abs() <= 1.0);

    let bottom = |vertical| draw(HorizontalAlign::Left, vertical).0[0][3];
    let baseline = bottom(VerticalAlign::Baseline);
    assert_eq!(baseline, 51.0);
    assert_eq!(bottom(VerticalAlign::Top) - baseline, 18.0);
    assert_eq!(bottom(VerticalAlign::Middle) - baseline, 7.0);
    assert_eq!(bottom(VerticalAlign::Bottom) - baseline, -4.0);
}

#[test]
fn lines_end_between_words() {
    let (word, space) = (width(11.0, "ooo"), width(11.0, " "));
    assert_eq!(lines(1000.0, "ooo ooo ooo"), ["ooo ooo ooo"]);
    let two = word * 2.0 + space;
    assert_eq!(lines(two, "ooo ooo ooo"), ["ooo ooo", "ooo"]);
    assert_eq!(lines(two - 1.0, "ooo ooo ooo"), ["ooo", "ooo", "ooo"]);
    // A word that is too long breaks anywhere.
    assert_eq!(lines(word, "ooooooo"), ["ooo", "ooo", "o"]);
    assert_eq!(lines(1000.0, "ooo\nooo\n\nooo"), ["ooo", "ooo", "", "ooo"]);
    assert_eq!(lines(1000.0, "ooo\r\nooo"), ["ooo", "ooo"]);
    // Lines do not start with spaces.
    assert_eq!(lines(1000.0, "  ooo\n oo"), ["ooo", "oo"]);
    assert!(lines(1000.0, "").is_empty());

    let rows = rows(two, "ooo ooo ooo");
    assert_eq!((rows[0].width, rows[0].rest), (two, "ooo"));
    assert_eq!(rows[1].rest, "");
}

#[test]
fn more_lines_come_with_the_rest_of_the_text() {
    let mut context = context();
    let mut buffer = [TextRow::default(); 2];
    let mut text = "a\nb\nc\nd\ne";
    let mut lines = vec![];
    loop {
        let rows = context.text_break_lines(text, 1000.0, &mut buffer);
        let Some(last) = rows.last() else { break };
        lines.extend(rows.iter().map(|row| row.text));
        text = last.rest;
    }
    assert_eq!(lines, ["a", "b", "c", "d", "e"]);
}

#[test]
fn a_box_has_the_lines_below_each_other() {
    let mut context = context();
    context.font_size(11.0);
    context.text_line_height(2.0);
    let [left, top, right, bottom] = context.text_box_bounds(10.0, 20.0, 1000.0, "ooo\nooo\n");
    assert!((left - 10.0).abs() <= 1.0);
    assert_eq!(top, 20.0);
    assert!((right - 10.0 - width(11.0, "ooo")).abs() <= 1.0);
    // Two lines, and the last one is as high as the font.
    assert!((bottom - 20.0 - 33.0).abs() < 0.001);

    context.text_box(10.0, 20.0, 1000.0, "ooo\nooo\n");
    let quads = quads(context.end_frame());
    assert_eq!(quads.len(), 6);
    assert_eq!(quads[3][1] - quads[0][1], 22.0);
    assert_eq!(quads[3][0], quads[0][0]);
}

#[test]
fn glyphs_have_positions() {
    let mut context = context();
    context.font_size(11.0);
    let mut buffer = [Default::default(); 8];
    let text = "o\u{e9}VA";
    let positions = context.text_glyph_positions(100.0, 0.0, text, &mut buffer);
    let starts: Vec<_> = positions.iter().map(|position| position.start).collect();
    assert_eq!(starts, [0, 1, 3, 4]);
    let mut x = 100.0;
    for (position, character) in positions.iter().zip(text.chars()) {
        assert_eq!(position.x, x);
        assert!(position.min_x <= x && position.max_x > x);
        x += width(11.0, &character.to_string());
    }
}

#[test]
fn fonts_have_metrics() {
    let mut context = context();
    context.font_size(22.0);
    let metrics = context.text_metrics();
    assert_eq!(metrics.descender, -4.0);
    assert_eq!(metrics.line_height, 22.0);
    assert!(context.find_font("test").is_some());
    assert!(context.find_font("other").is_none());
    assert!(context.create_font_mem("broken", &[0; 64][..]).is_err());
}

#[test]
fn glyphs_have_the_color_and_the_scissor_of_the_text() {
    let mut context = context();
    context.scissor(0.0, 0.0, 64.0, 25.0);
    context.fill_color(Color::rgb(200, 100, 0));
    context.font_size(44.0);
    // The second character is a block.
    context.text(0.0, 0.0, "oI");
    let mut frame = context.end_frame().clone();
    let [_, [left, top, right, bottom]] = quads(&frame)[..] else {
        panic!("there are two glyphs");
    };
    assert!(top < 20.0 && bottom > 30.0);
    frame.view = [64.0; 2];
    let mut picture = Picture::new(64, 64);
    picture.draw(&frame);
    let x = ((left + right) / 2.0) as usize;
    assert_eq!(picture.pixel(x, 24), [200, 100, 0, 255]);
    assert_eq!(picture.pixel(x, 25), [0, 0, 0, 255]);
}

#[test]
fn glyphs_can_have_soft_edges() {
    let coverage = |blur| {
        let mut context = context();
        context.begin_frame(64.0, 64.0, 1.0);
        context.font_face("test");
        context.fill_paint(Paint::from(Color::rgb(255, 255, 255)));
        context.text_align(VerticalAlign::Top);
        context.font_size(44.0);
        context.font_blur(blur);
        context.text(20.0, 0.0, "I");
        let mut picture = Picture::new(64, 64);
        picture.draw(context.end_frame());
        let row: Vec<_> = (0..64).map(|x| picture.pixel(x, 30)[0]).collect();
        row.iter().filter(|value| (1..255).contains(*value)).count()
    };
    assert!(coverage(0.0) <= 2);
    assert!(coverage(4.0) > 8);
}

#[test]
fn a_glyph_is_only_drawn_into_the_image_once() {
    let mut context = context();
    context.text(0.0, 0.0, "ooo");
    let frame = context.end_frame();
    let [
        ImageUpdate::Create { info, .. },
        ImageUpdate::Write { rows, pixels, .. },
    ] = &frame.images[..]
    else {
        panic!("there is one new image with glyphs");
    };
    assert_eq!((info.width, info.height), (512, 512));
    assert_eq!(pixels.len(), 512 * rows.len());

    let mut again = |text| {
        context.begin_frame(640.0, 480.0, 1.0);
        context.font_face("test");
        context.text(5.0, 5.0, text);
        context.end_frame().images.clone()
    };
    assert!(again("o").is_empty());
    assert!(matches!(again("x")[..], [ImageUpdate::Write { .. }]));
}

/// Draws one line for each size.
fn draw_sizes(context: &mut Context<'_>, sizes: Range<u32>, text: &str) -> Frame {
    context.begin_frame(600.0, 480.0, 1.0);
    context.font_face("test");
    context.fill_color(Color::rgb(255, 255, 255));
    context.text_align(VerticalAlign::Top);
    for size in sizes {
        context.font_size(size as f32);
        context.text(0.0, size as f32 * 5.0, text);
    }
    context.end_frame().clone()
}

#[test]
fn a_full_image_makes_room_in_a_new_one() {
    const TEXT: &str = "BCDEFGHoAV";
    // With an own context for each line, the first image is large enough.
    let mut expected = Picture::new(600, 480);
    for size in 66..88 {
        expected.draw(&draw_sizes(&mut context(), size..size + 1, TEXT));
    }
    let mut context = context();
    let mut picture = Picture::new(600, 480);
    let mut sizes = vec![];
    for _ in 0..3 {
        let frame = draw_sizes(&mut context, 66..88, TEXT);
        picture.clear([0, 0, 0, 255]);
        picture.draw(&frame);
        assert!(picture.pixels() == expected.pixels());
        sizes.push(created(&frame));
    }
    // The larger image has room for all glyphs, and stays.
    assert_eq!(sizes, [vec![[512, 512], [1024, 512]], vec![], vec![]]);
}

#[test]
fn there_are_never_too_many_images() {
    let mut context = context();
    let mut count = 0_usize;
    let mut largest = 0;
    for _ in 0..4 {
        let frame = draw_sizes(&mut context, 330..390, "BCDEFGHIJKLMNOPQRSTUVWXYZ");
        for update in &frame.images {
            match update {
                ImageUpdate::Create { .. } => count += 1,
                ImageUpdate::Delete { .. } => count -= 1,
                ImageUpdate::Write { .. } => {}
            }
            largest = largest.max(count);
        }
    }
    assert_eq!(largest, 4);
}
