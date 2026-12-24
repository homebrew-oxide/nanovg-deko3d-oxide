// SPDX-License-Identifier: Zlib
// Copyright (c) 2009-2013 Mikko Mononen memon@inside.org

use std::sync::LazyLock;

use fontstash::{
    Area, AtlasChange, FontStash, GlyphBitmap, GlyphError, HorizontalAlign, MAX_STATES, Origin,
    Quad, Renderer, StateError, VERTEX_BATCH, Vertex, VerticalAlign,
};

/// The glyphs of `A` are 600 units wide, and there are -80 units between `A` and `V`. A line goes
/// from -200 to 900, which has 100 for the gap between lines.
static FONT: LazyLock<Vec<u8>> = LazyLock::new(stb_truetype::test_font);

fn stash(width: u32, height: u32, origin: Origin) -> FontStash<'static> {
    let mut stash = FontStash::new(width, height, origin);
    stash.add_font_mem("test", &FONT[..], 0).unwrap();
    stash.set_size(20.0);
    stash
}

/// Notes what it is told.
#[derive(Default)]
struct Recorder {
    updates: Vec<Area>,
    draws: Vec<Vec<Vertex>>,
    change: Option<AtlasChange>,
    resizes: Vec<(u32, u32)>,
}

impl Renderer for Recorder {
    fn update(&mut self, area: Area, _pixels: &[u8]) {
        self.updates.push(area);
    }

    fn draw(&mut self, vertices: &[Vertex]) {
        self.draws.push(vertices.to_vec());
    }

    fn atlas_full(&mut self, _width: u32, _height: u32) -> Option<AtlasChange> {
        self.change
    }

    fn resize(&mut self, width: u32, height: u32) -> bool {
        self.resizes.push((width, height));
        true
    }
}

fn quads(stash: &mut FontStash, text: &str) -> Vec<Result<Quad, GlyphError>> {
    let mut iter = stash.text_iter(0.0, 0.0, text, GlyphBitmap::Required);
    std::iter::from_fn(|| iter.as_mut()?.advance(stash)).collect()
}

#[test]
fn glyphs_become_triangles() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    stash.set_color(0x1234_5678);
    let mut recorder = Recorder::default();
    // 12 pixels for `A`, 8 for `V`, and -1.6 in between.
    assert_eq!(stash.draw_text(&mut recorder, 5.0, 30.0, "AV"), 24.0);
    let [vertices] = &recorder.draws[..] else {
        panic!("one text is one call");
    };
    assert_eq!(vertices.len(), 12);
    assert!(vertices.iter().all(|vertex| vertex.color == 0x1234_5678));
    // The outline goes from 1 to 11 and up to 14, with one pixel more on each side.
    let [upper_left, lower_right] = [vertices[0], vertices[1]];
    assert_eq!(upper_left.position, [5.0, 15.0]);
    assert_eq!(lower_right.position, [17.0, 31.0]);
    assert_eq!(upper_left.texture, [3.0 / 64.0, 1.0 / 64.0]);
    assert_eq!(lower_right.texture, [15.0 / 64.0, 17.0 / 64.0]);
    let changed = Area {
        left: 0,
        top: 0,
        right: 26,
        bottom: 18,
    };
    assert_eq!(recorder.updates, [changed]);
    assert_eq!(stash.take_changes(), None);

    // The second time, everything is in the texture.
    stash.draw_text(&mut recorder, 5.0, 30.0, "AV");
    assert_eq!(recorder.updates.len(), 1);
    assert_eq!(recorder.draws[0], recorder.draws[1]);
}

#[test]
fn long_texts_are_drawn_in_batches() {
    let mut recorder = Recorder::default();
    stash(64, 64, Origin::TopLeft).draw_text(&mut recorder, 0.0, 0.0, &"A".repeat(200));
    let lengths: Vec<_> = recorder.draws.iter().map(Vec::len).collect();
    assert_eq!(lengths, [VERTEX_BATCH / 6 * 6, 1200 - VERTEX_BATCH / 6 * 6]);
}

#[test]
fn the_position_can_be_any_part_of_the_text() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    let mut bounds = |horizontal: HorizontalAlign, vertical: VerticalAlign| {
        stash.set_align((horizontal, vertical));
        let bounds = stash.text_bounds(100.0, 50.0, "AA");
        assert_eq!(bounds.advance, 24.0);
        (bounds.bounds, stash.line_bounds(50.0).unwrap())
    };
    let near = |a: [f32; 2], b: [f32; 2]| (0..2).all(|index| (a[index] - b[index]).abs() < 1e-4);

    let (area, line) = bounds(HorizontalAlign::Left, VerticalAlign::Baseline);
    assert_eq!(area, [100.0, 35.0, 124.0, 51.0]);
    // 900 and -200 units of 1100, and the size is the height of a line.
    assert!(near(line, [50.0 - 180.0 / 11.0, 50.0 + 40.0 / 11.0]));
    let (area, line) = bounds(HorizontalAlign::Center, VerticalAlign::Top);
    assert_eq!((area[0], area[2]), (88.0, 112.0));
    assert!(near(line, [50.0, 70.0]));
    let (area, line) = bounds(HorizontalAlign::Right, VerticalAlign::Bottom);
    assert_eq!((area[0], area[2]), (76.0, 100.0));
    assert!(near(line, [30.0, 50.0]));
    let (_, line) = bounds(HorizontalAlign::Left, VerticalAlign::Middle);
    assert!(near(line, [40.0, 60.0]));
}

#[test]
fn y_can_go_up() {
    let mut stash = stash(64, 64, Origin::BottomLeft);
    let bounds = stash.text_bounds(0.0, 50.0, "A").bounds;
    assert_eq!(bounds, [0.0, 49.0, 12.0, 65.0]);
    let quad = quads(&mut stash, "A")[0].unwrap();
    assert_eq!((quad.y0, quad.y1), (15.0, -1.0));
    let [low, high] = stash.line_bounds(50.0).unwrap();
    let metrics = stash.vertical_metrics().unwrap();
    assert!((metrics.line_height - 20.0).abs() < 1e-4);
    assert_eq!(low, 50.0 + metrics.descender);
    assert!((high - (50.0 + metrics.ascender)).abs() < 1e-4);
}

#[test]
fn the_renderer_decides_what_happens_when_the_texture_is_full() {
    // Two glyphs of 14 by 18 pixels fit next to the white area.
    let text = "ABCD";
    let draw = |change| {
        let mut stash = stash(34, 20, Origin::TopLeft);
        let mut recorder = Recorder {
            change,
            ..Recorder::default()
        };
        stash.draw_text(&mut recorder, 0.0, 0.0, text);
        let lengths: Vec<_> = recorder.draws.iter().map(Vec::len).collect();
        (lengths, recorder.resizes, stash.atlas_size())
    };
    assert_eq!(draw(None), (vec![12], vec![], [34, 20]));
    let expand = AtlasChange::Expand {
        width: 10,
        height: 40,
    };
    assert_eq!(draw(Some(expand)), (vec![12, 12], vec![(34, 40)], [34, 40]));
    let reset = AtlasChange::Reset {
        width: 34,
        height: 20,
    };
    assert_eq!(draw(Some(reset)), (vec![12, 12], vec![(34, 20)], [34, 20]));
}

#[test]
fn a_larger_texture_keeps_its_glyphs() {
    let mut stash = stash(34, 20, Origin::TopLeft);
    let before = quads(&mut stash, "A")[0].unwrap();
    let pixels = stash.texture_data().to_vec();
    stash.expand_atlas(68, 40);
    let changed = Area {
        left: 0,
        top: 0,
        right: 34,
        bottom: 18,
    };
    assert_eq!(stash.take_changes(), Some(changed));
    for (old, new) in pixels.chunks(34).zip(stash.texture_data().chunks(68)) {
        assert_eq!((old, &[0; 34][..]), new.split_at(34));
    }
    let after = quads(&mut stash, "A")[0].unwrap();
    assert_eq!((after.s1, after.t1), (before.s1 / 2.0, before.t1 / 2.0));
    assert_eq!(stash.take_changes(), None);
    assert!(quads(&mut stash, "BCDEFG").iter().all(Result::is_ok));

    stash.reset_atlas(34, 20);
    assert_eq!(stash.atlas_size(), [34, 20]);
    assert_eq!(quads(&mut stash, "A"), [Ok(before)]);
}

#[test]
fn other_fonts_help_out() {
    let mut stash = stash(256, 256, Origin::TopLeft);
    let base = stash.font_by_name("test").unwrap();
    let other = stash.add_font_mem("other", FONT.clone(), 0).unwrap();
    assert_eq!(stash.font_by_name("other"), Some(other));
    assert_eq!(stash.font_by_name("third"), None);
    assert!(stash.add_font_mem("broken", &FONT[..50], 0).is_err());

    // Neither of them has the character, so the glyph for missing ones comes from the first.
    let missing = quads(&mut stash, "\u{3042}");
    stash.add_fallback_font(base, other);
    assert_eq!(quads(&mut stash, "\u{3042}"), missing);
    stash.reset_fallback_fonts(base);
    // The glyph is made again.
    assert_ne!(quads(&mut stash, "\u{3042}"), missing);
}

#[test]
fn blur_makes_glyphs_larger_and_softer() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    let sharp = quads(&mut stash, "A")[0].unwrap();
    stash.set_blur(3.0);
    let soft = quads(&mut stash, "A")[0].unwrap();
    assert_eq!((soft.x0, soft.x1), (sharp.x0 - 3.0, sharp.x1 + 3.0));
    assert_eq!((soft.y0, soft.y1), (sharp.y0 - 3.0, sharp.y1 + 3.0));

    let sum = |quad: Quad| {
        let [left, right] = [quad.s0, quad.s1].map(|s| (s * 64.0) as usize);
        let [top, bottom] = [quad.t0, quad.t1].map(|t| (t * 64.0) as usize);
        let rows = stash.texture_data().chunks(64).take(bottom).skip(top);
        let pixels = rows.flat_map(|row| &row[left..right]);
        pixels.fold((0, 0), |(sum, max), &pixel| {
            (sum + u32::from(pixel), max.max(pixel))
        })
    };
    let ((sharp_sum, sharp_max), (soft_sum, soft_max)) = (sum(sharp), sum(soft));
    assert_eq!(sharp_max, 255);
    assert!(soft_max < 255);
    // Some of the light gets lost by rounding, and at the border.
    assert!(soft_sum < sharp_sum && soft_sum > sharp_sum / 2);
}

#[test]
fn settings_can_be_stored() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    assert_eq!(stash.pop_state(), Err(StateError::Underflow));
    stash.push_state().unwrap();
    stash.set_spacing(5.0);
    assert_eq!(stash.text_bounds(0.0, 0.0, "AAA").advance, 46.0);
    stash.clear_state();
    assert_eq!(stash.text_bounds(0.0, 0.0, "AAA").advance, 21.0);
    stash.pop_state().unwrap();
    assert_eq!(stash.text_bounds(0.0, 0.0, "AAA").advance, 36.0);
    for _ in 1..MAX_STATES {
        stash.push_state().unwrap();
    }
    assert_eq!(stash.push_state(), Err(StateError::Overflow));
}

#[test]
fn some_texts_have_no_glyphs() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    assert_eq!(quads(&mut stash, ""), []);
    stash.set_size(0.1);
    assert_eq!(quads(&mut stash, "A"), [Err(GlyphError::TooSmall)]);
    let mut empty = FontStash::new(64, 64, Origin::TopLeft);
    assert!(
        empty
            .text_iter(0.0, 0.0, "A", GlyphBitmap::Optional)
            .is_none()
    );
    assert_eq!(empty.text_bounds(3.0, 4.0, "A"), Default::default());
    assert_eq!(empty.vertical_metrics(), None);
    let mut recorder = Recorder::default();
    assert_eq!(empty.draw_text(&mut recorder, 3.0, 4.0, "A"), 3.0);
    assert!(recorder.draws.is_empty());
}

#[test]
fn the_texture_can_be_drawn() {
    let mut stash = stash(64, 64, Origin::TopLeft);
    let mut recorder = Recorder::default();
    stash.draw_debug(&mut recorder, 10.0, 20.0);
    let [vertices] = &recorder.draws[..] else {
        panic!("this fits into one batch");
    };
    // The background, the texture, and the skyline with one step after the white area.
    assert_eq!(vertices.len(), 4 * 6);
    assert_eq!(vertices[7].position, [74.0, 84.0]);
    assert_eq!(vertices[7].texture, [1.0, 1.0]);
    assert_eq!(vertices[12].position, [10.0, 22.0]);
    assert_eq!(vertices[13].position, [12.0, 23.0]);
    assert_eq!(vertices[19].position, [74.0, 21.0]);
}
