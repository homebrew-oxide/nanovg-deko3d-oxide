// SPDX-License-Identifier: Zlib
// Copyright (c) 2020 Adubbz, Mikko Mononen memon@inside.org

//! Shapes, paints and the state, as triangles and as pictures.

use nanovg::{
    Blend, BlendFactor, Color, CompositeOperation, Context, Flags, Frame, ImageFlags, LineCap,
    LineJoin, MAX_STATES, Paint, Picture, Shape, Transform, Vertex, Winding,
};

const BLACK: [u8; 4] = [0, 0, 0, 255];
const WHITE: Color = Color::rgb(255, 255, 255);

fn frame(draw: impl FnOnce(&mut Context<'_>)) -> Frame {
    let mut context = Context::new(Flags::ANTIALIAS | Flags::STENCIL_STROKES);
    context.begin_frame(40.0, 40.0, 1.0);
    context.fill_color(WHITE);
    context.stroke_color(WHITE);
    draw(&mut context);
    context.end_frame().clone()
}

/// Draws on a black picture of 40 by 40 pixels.
fn picture(draw: impl FnOnce(&mut Context<'_>)) -> Picture {
    let mut picture = Picture::new(40, 40);
    picture.draw(&frame(draw));
    picture
}

/// The red part of a picture.
fn red(draw: impl FnOnce(&mut Context<'_>)) -> Box<dyn Fn(usize, usize) -> u8> {
    let picture = picture(draw);
    Box::new(move |x, y| picture.pixel(x, y)[0])
}

fn everything(context: &mut Context<'_>) {
    context.begin_path();
    context.rect(0.0, 0.0, 40.0, 40.0);
    context.fill();
}

#[test]
fn a_rectangle_is_a_fan_with_a_soft_edge() {
    let frame = frame(|context| {
        context.rect(10.0, 20.0, 100.0, 50.0);
        context.fill();
    });
    let vertex = |[x, y]: [f32; 2], u| Vertex { x, y, u, v: 1.0 };
    let inner = [[10.5, 20.5], [10.5, 69.5], [109.5, 69.5], [109.5, 20.5]];
    let outer = [[9.5, 19.5], [9.5, 70.5], [110.5, 70.5], [110.5, 19.5]];
    let fan = inner.map(|at| vertex(at, 0.5));
    let strip =
        [0, 1, 2, 3, 0].map(|corner| [vertex(inner[corner], 0.5), vertex(outer[corner], 1.0)]);
    assert_eq!(frame.vertices, [&fan, strip.as_flattened()].concat());
    assert_eq!(frame.calls.len(), 1);
    assert_eq!(frame.calls[0].shape, Shape::ConvexFill { contours: 0..1 });
    assert_eq!(
        (&frame.contours[0].fill, &frame.contours[0].stroke),
        (&(0..4), &(4..14))
    );
}

#[test]
fn whole_pixels_have_sharp_edges() {
    let pixel = red(|context| {
        context.rect(10.0, 10.0, 10.0, 5.0);
        context.fill();
    });
    assert_eq!([9, 10, 19, 20].map(|x| pixel(x, 12)), [0, 255, 255, 0]);
    assert_eq!([9, 10, 14, 15].map(|y| pixel(15, y)), [0, 255, 255, 0]);
}

#[test]
fn an_edge_inside_of_a_pixel_covers_a_part_of_it() {
    let draw = |is_smooth| {
        let pixel = red(|context| {
            context.shape_anti_alias(is_smooth);
            context.rect(10.25, 10.0, 10.0, 10.0);
            context.fill();
        });
        [9, 10, 19, 20, 21].map(|x| pixel(x, 15))
    };
    assert_eq!(draw(true), [0, 191, 255, 64, 0]);
    assert_eq!(draw(false), [0, 255, 255, 0, 0]);
}

#[test]
fn rounded_corners_are_open() {
    let pixel = red(|context| {
        context.rounded_rect(0.0, 0.0, 40.0, 40.0, 10.0);
        context.fill();
    });
    for [x, y] in [[0, 0], [39, 0], [0, 39], [39, 39]] {
        assert_eq!(pixel(x, y), 0);
    }
    // The arc goes through (2.93, 2.93).
    assert!((1..255).contains(&pixel(2, 3)));
    assert_eq!((pixel(1, 2), pixel(4, 4)), (0, 255));
    assert_eq!(
        [(0, 20), (20, 0), (39, 20)].map(|(x, y)| pixel(x, y)),
        [255; 3]
    );

    let vertices = |radius| {
        let frame = frame(|context| {
            context.rounded_rect(0.0, 0.0, 20.0, 20.0, radius);
            context.fill();
        });
        frame.vertices
    };
    // A large radius ends in the middle of the sides, and a tiny one makes no difference.
    assert_eq!(vertices(99.0), vertices(10.0));
    assert_eq!(vertices(0.05).len(), 4 + 10);
}

#[test]
fn corners_can_have_different_radii() {
    let pixel = red(|context| {
        context.rounded_rect_varying(0.0, 0.0, 40.0, 40.0, [0.0, 10.0, 5.0, 20.0]);
        context.fill();
    });
    // From the top left clockwise. An arc is 0.29 of its radius away from the corner.
    assert_eq!((pixel(0, 0), pixel(37, 2), pixel(35, 4)), (255, 0, 255));
    assert_eq!((pixel(39, 39), pixel(36, 36)), (0, 255));
    assert_eq!((pixel(4, 35), pixel(7, 32)), (0, 255));
}

#[test]
fn a_circle_has_the_right_size() {
    let pixel = red(|context| {
        context.ellipse(20.0, 20.0, 15.0, 5.0);
        context.fill();
    });
    let columns = (0..40).filter(|&x| pixel(x, 20) > 127).count();
    let rows = (0..40).filter(|&y| pixel(20, y) > 127).count();
    assert_eq!((columns, rows), (30, 10));
    let area: u32 = (0..1600).map(|at| u32::from(pixel(at % 40, at / 40))).sum();
    // The curves turn into lines that are up to a quarter of a pixel inside.
    let expected = std::f32::consts::PI * 15.0 * 5.0;
    let missing = expected - area as f32 / 255.0;
    assert!((0.0..expected * 0.04).contains(&missing), "{missing}");
}

#[test]
fn an_arc_goes_in_its_direction() {
    use std::f32::consts::FRAC_PI_2;
    let draw = |direction| {
        let pixel = red(|context| {
            context.move_to(20.0, 20.0);
            context.arc(20.0, 20.0, 15.0, 0.0, FRAC_PI_2, direction);
            context.close_path();
            context.fill();
        });
        [[26, 26], [13, 26], [13, 13], [26, 13]].map(|[x, y]| pixel(x, y))
    };
    assert_eq!(draw(Winding::Cw), [255, 0, 0, 0]);
    assert_eq!(draw(Winding::Ccw), [0, 255, 255, 255]);
}

#[test]
fn shapes_that_overlap_are_one_shape() {
    let cross = |context: &mut Context<'_>| {
        context.fill_color(Color::rgba(255, 255, 255, 128));
        context.ellipse(20.0, 20.0, 4.0, 12.0);
        context.ellipse(20.0, 20.0, 12.0, 4.0);
        context.fill();
    };
    let frame = frame(cross);
    assert!(matches!(&frame.calls[0].shape, Shape::Fill { contours, .. } if *contours == (0..2)));
    let mut picture = Picture::new(40, 40);
    picture.draw(&frame);
    for [x, y] in [[20, 20], [20, 10], [10, 20]] {
        assert_eq!(picture.pixel(x, y)[0], 128);
    }
    assert_eq!(picture.pixel(12, 12), BLACK);
    // The stencil buffer is empty again.
    picture.draw(&frame);
    for [x, y] in [[20, 20], [20, 10], [10, 20]] {
        assert_eq!(picture.pixel(x, y)[0], 192);
    }
}

#[test]
fn a_hole_stays_empty() {
    let pixel = red(|context| {
        context.rect(5.0, 5.0, 30.0, 30.0);
        context.rounded_rect(10.0, 10.0, 20.0, 20.0, 5.0);
        context.path_winding(Winding::HOLE);
        context.fill();
    });
    assert_eq!(
        [4, 5, 9, 10, 29, 30, 34, 35].map(|x| pixel(x, 20)),
        [0, 255, 255, 0, 0, 255, 255, 0]
    );
    // Behind the round corner.
    assert_eq!(pixel(10, 10), 255);
}

/// A line from (10, 20) to (30, 20) with a width of 10.
fn line(cap: LineCap) -> Box<dyn Fn(usize, usize) -> u8> {
    red(|context| {
        context.stroke_width(10.0);
        context.line_cap(cap);
        context.move_to(10.0, 20.0);
        context.line_to(30.0, 20.0);
        context.stroke();
    })
}

#[test]
fn lines_have_caps() {
    let butt = line(LineCap::Butt);
    assert_eq!([14, 15, 24, 25].map(|y| butt(20, y)), [0, 255, 255, 0]);
    assert_eq!([9, 10, 29, 30].map(|x| butt(x, 20)), [0, 255, 255, 0]);
    let square = line(LineCap::Square);
    assert_eq!([4, 5, 34, 35].map(|x| square(x, 20)), [0, 255, 255, 0]);
    assert_eq!((square(5, 15), square(34, 24)), (255, 255));
    let round = line(LineCap::Round);
    assert_eq!([4, 6, 33, 35].map(|x| round(x, 20)), [0, 255, 255, 0]);
    assert_eq!((round(5, 15), round(34, 24)), (0, 0));
}

#[test]
fn lines_have_joins() {
    let corner = |join, limit| {
        let pixel = red(|context| {
            context.stroke_width(10.0);
            context.line_join(join);
            context.miter_limit(limit);
            context.move_to(35.0, 10.0);
            context.line_to(10.0, 10.0);
            context.line_to(10.0, 35.0);
            context.stroke();
        });
        // The outer corner, and a bit further inside.
        [pixel(5, 5), pixel(6, 7), pixel(8, 8)]
    };
    assert_eq!(corner(LineJoin::Miter, 10.0), [255; 3]);
    assert_eq!(corner(LineJoin::Miter, 1.0), corner(LineJoin::Bevel, 10.0));
    let [tip, _, inside] = corner(LineJoin::Bevel, 10.0);
    assert_eq!((tip, inside), (0, 255));
    let [tip, round, inside] = corner(LineJoin::Round, 10.0);
    assert_eq!((tip, inside), (0, 255));
    assert!(round > corner(LineJoin::Bevel, 10.0)[1]);
}

#[test]
fn a_stroke_that_crosses_itself_is_drawn_once() {
    let draw = |flags| {
        let mut context = Context::new(flags);
        context.begin_frame(40.0, 40.0, 1.0);
        context.stroke_color(Color::rgba(255, 255, 255, 128));
        context.stroke_width(6.0);
        context.move_to(5.0, 5.0);
        context.line_to(35.0, 35.0);
        context.line_to(35.0, 5.0);
        context.line_to(5.0, 35.0);
        context.stroke();
        let mut picture = Picture::new(40, 40);
        picture.draw(context.end_frame());
        [picture.pixel(20, 20)[0], picture.pixel(12, 12)[0]]
    };
    assert_eq!(draw(Flags::ANTIALIAS), [192, 128]);
    assert_eq!(draw(Flags::ANTIALIAS | Flags::STENCIL_STROKES), [128, 128]);
}

#[test]
fn thin_strokes_are_transparent() {
    let pixel = red(|context| {
        context.stroke_width(0.5);
        context.move_to(0.0, 20.5);
        context.line_to(40.0, 20.5);
        context.stroke();
    });
    // The alpha is the square of the width.
    assert_eq!([19, 20, 21].map(|y| pixel(20, y)), [0, 64, 0]);
}

#[test]
fn a_linear_gradient_goes_from_its_start_to_its_end() {
    let fill = |start, end| {
        red(move |context| {
            let black = Color::rgb(0, 0, 0);
            context.fill_paint(Paint::linear_gradient(start, end, black, WHITE));
            everything(context);
        })
    };
    let pixel = fill([10.0, 0.0], [30.0, 0.0]);
    for (x, expected) in [(5, 0), (10, 6), (19, 121), (20, 134), (29, 249), (35, 255)] {
        assert!(
            pixel(x, 20).abs_diff(expected) <= 1,
            "{x}: {}",
            pixel(x, 20)
        );
        assert_eq!(pixel(x, 20), pixel(x, 0));
    }
    // Without a direction, it goes down over one pixel.
    let pixel = fill([20.0; 2], [20.0; 2]);
    assert_eq!((pixel(20, 18), pixel(20, 21)), (0, 255));
}

#[test]
fn a_box_gradient_fades_around_its_edge() {
    let pixel = red(|context| {
        context.fill_paint(Paint::box_gradient(
            [10.0, 10.0, 20.0, 20.0],
            0.0,
            10.0,
            WHITE,
            WHITE.with_alpha(0),
        ));
        everything(context);
    });
    // Half of it is left at the edge, and it ends 5 pixels before and after.
    for (x, expected) in [(4, 0), (5, 13), (9, 115), (10, 140), (14, 242), (15, 255)] {
        assert!(
            pixel(x, 20).abs_diff(expected) <= 1,
            "{x}: {}",
            pixel(x, 20)
        );
        assert_eq!(pixel(39 - x, 20), pixel(x, 20));
        assert_eq!(pixel(20, x), pixel(x, 20));
    }
}

#[test]
fn a_radial_gradient_has_two_radii() {
    let pixel = red(|context| {
        let black = Color::rgb(0, 0, 0);
        context.fill_paint(Paint::radial_gradient([20.0; 2], 5.0, 15.0, WHITE, black));
        everything(context);
    });
    for (x, expected) in [(20, 255), (24, 255), (30, 115), (35, 0), (39, 0)] {
        assert!(
            pixel(x, 20).abs_diff(expected) <= 2,
            "{x}: {}",
            pixel(x, 20)
        );
    }
}

#[test]
fn images_can_repeat_and_flip() {
    // Red, green and blue, white.
    let pixels = [
        [255, 0, 0, 255],
        [0, 255, 0, 255],
        [0, 0, 255, 255],
        [255, 255, 255, 255],
    ];
    let draw = |flags, points: [[usize; 2]; 4]| {
        let picture = picture(|context| {
            let flags = ImageFlags::NEAREST | flags;
            let image = context.create_image_rgba(2, 2, flags, pixels.as_flattened());
            assert_eq!(context.image_size(image), Some([2, 2]));
            context.fill_paint(Paint::image_pattern(
                10.0, 10.0, 10.0, 10.0, 0.0, image, 1.0,
            ));
            everything(context);
        });
        points.map(|[x, y]| picture.pixel(x, y))
    };
    let inside = [[12, 12], [17, 12], [12, 17], [17, 17]];
    let [red, green, blue, white] = pixels;
    assert_eq!(draw(ImageFlags::empty(), inside), pixels);
    assert_eq!(draw(ImageFlags::FLIP_Y, inside), [blue, white, red, green]);
    // Without repeating, the last pixels go on.
    let outside = [[22, 12], [7, 12], [12, 22], [12, 7]];
    assert_eq!(draw(ImageFlags::empty(), outside), [green, red, blue, red]);
    assert_eq!(draw(ImageFlags::REPEAT_X, outside), [red, green, blue, red]);
    assert_eq!(draw(ImageFlags::REPEAT_Y, outside), [green, red, red, blue]);
}

#[test]
fn images_change_from_frame_to_frame() {
    let mut context = Context::new(Flags::ANTIALIAS);
    let mut picture = Picture::new(4, 4);
    let image = context.create_image_rgba(1, 1, ImageFlags::empty(), [255, 0, 0, 128]);
    let premultiplied =
        context.create_image_rgba(1, 1, ImageFlags::PREMULTIPLIED, [128, 0, 0, 128]);
    let mut draw = |context: &mut Context<'_>, image| {
        context.begin_frame(4.0, 4.0, 1.0);
        context.fill_paint(Paint::image_pattern(0.0, 0.0, 4.0, 4.0, 0.0, image, 1.0));
        everything(context);
        picture.clear(BLACK);
        picture.draw(context.end_frame());
        picture.pixel(1, 1)
    };
    assert_eq!(draw(&mut context, image), [128, 0, 0, 255]);
    assert_eq!(draw(&mut context, premultiplied), [128, 0, 0, 255]);
    context.update_image(image, [0, 255, 0, 255]);
    assert_eq!(draw(&mut context, image), [0, 255, 0, 255]);
    context.delete_image(image);
    assert_eq!(context.image_size(image), None);
}

#[test]
fn files_become_images() {
    let mut context = Context::new(Flags::ANTIALIAS);
    let file = b"P6 2 1 255\n\xFF\0\0\0\0\xFF";
    let image = context.create_image_mem(ImageFlags::empty(), file).unwrap();
    assert_eq!(context.image_size(image), Some([2, 1]));
    assert!(context.create_image_mem(ImageFlags::empty(), b"").is_err());
}

#[test]
fn the_scissor_limits_shapes_until_it_is_removed() {
    let draw = |scissor: &dyn Fn(&mut Context<'_>)| {
        red(|context| {
            scissor(context);
            everything(context);
        })
    };
    let pixel = draw(&|context| context.scissor(10.0, 20.0, 5.0, 10.0));
    assert_eq!([9, 10, 14, 15].map(|x| pixel(x, 25)), [0, 255, 255, 0]);
    assert_eq!([19, 20, 29, 30].map(|y| pixel(12, y)), [0, 255, 255, 0]);

    let pixel = draw(&|context| context.scissor(10.0, 20.0, -5.0, 10.0));
    assert_eq!(pixel(12, 25), 0);

    let pixel = draw(&|context| {
        context.scissor(10.0, 10.0, 10.0, 10.0);
        context.intersect_scissor(15.0, 5.0, 10.0, 10.0);
    });
    assert_eq!([14, 15, 19, 20].map(|x| pixel(x, 12)), [0, 255, 255, 0]);
    assert_eq!([9, 10, 14, 15].map(|y| pixel(17, y)), [0, 255, 255, 0]);

    let pixel = draw(&|context| {
        context.scissor(10.0, 20.0, 5.0, 10.0);
        context.reset_scissor();
    });
    assert_eq!((pixel(0, 0), pixel(39, 39)), (255, 255));
}

#[test]
fn transforms_apply_to_what_comes_after_them() {
    let pixel = red(|context| {
        context.translate(20.0, 10.0);
        context.rotate(std::f32::consts::FRAC_PI_2);
        context.scale(2.0, 1.0);
        context.rect(0.0, 0.0, 10.0, 5.0);
        context.fill();
    });
    assert_eq!([14, 15, 19, 20].map(|x| pixel(x, 20)), [0, 255, 255, 0]);
    assert_eq!([9, 10, 29, 30].map(|y| pixel(17, y)), [0, 255, 255, 0]);

    let mut context = Context::new(Flags::empty());
    context.translate(3.0, 4.0);
    context.scale(2.0, 5.0);
    assert_eq!(context.current_transform().point(1.0, 1.0), [5.0, 9.0]);
    context.skew_x(std::f32::consts::FRAC_PI_4);
    context.reset_transform();
    assert_eq!(context.current_transform(), Transform::IDENTITY);
}

#[test]
fn transforms_have_an_inverse() {
    let transform = Transform::rotate(0.5)
        .multiply(Transform::scale(2.0, 3.0))
        .multiply(Transform::translate(5.0, 7.0));
    let [x, y] = transform.point(1.0, 2.0);
    let [x, y] = transform.inverse().unwrap().point(x, y);
    assert!((x - 1.0).abs() < 1e-5 && (y - 2.0).abs() < 1e-5);
    assert_eq!(Transform::scale(0.0, 1.0).inverse(), None);
}

#[test]
fn states_come_back() {
    let pixel = red(|context| {
        context.save();
        context.global_alpha(0.0);
        context.translate(100.0, 0.0);
        context.restore();
        everything(context);
    });
    assert_eq!(pixel(20, 20), 255);

    let mut context = Context::new(Flags::empty());
    for index in 0..2 * MAX_STATES {
        context.save();
        context.reset_transform();
        context.translate(index as f32, 0.0);
    }
    for _ in 0..2 * MAX_STATES {
        context.restore();
    }
    // There is always one state, and it is the first one.
    assert_eq!(context.current_transform(), Transform::IDENTITY);
}

#[test]
fn colors_mix_like_the_operation() {
    let draw = |blend: &dyn Fn(&mut Context<'_>)| {
        let mut context = Context::new(Flags::ANTIALIAS);
        context.begin_frame(40.0, 40.0, 1.0);
        blend(&mut context);
        context.fill_color(Color::rgba(0, 0, 255, 51));
        everything(&mut context);
        let mut picture = Picture::new(40, 40);
        picture.clear([102, 0, 0, 102]);
        picture.draw(context.end_frame());
        picture.pixel(20, 20)
    };
    let operation = |operation| draw(&|context| context.global_composite_operation(operation));
    // The source is (0, 0, 51, 51) with its alpha, which is 0.2, and that of the picture is 0.4.
    for (value, expected) in [
        (CompositeOperation::SourceOver, [82, 0, 51, 133]),
        (CompositeOperation::SourceIn, [0, 0, 20, 20]),
        (CompositeOperation::SourceOut, [0, 0, 31, 31]),
        (CompositeOperation::Atop, [82, 0, 20, 102]),
        (CompositeOperation::DestinationOver, [102, 0, 31, 133]),
        (CompositeOperation::DestinationIn, [20, 0, 0, 20]),
        (CompositeOperation::DestinationOut, [82, 0, 0, 82]),
        (CompositeOperation::DestinationAtop, [20, 0, 31, 51]),
        (CompositeOperation::Lighter, [102, 0, 51, 153]),
        (CompositeOperation::Copy, [0, 0, 51, 51]),
        (CompositeOperation::Xor, [82, 0, 31, 112]),
    ] {
        let pixel = operation(value);
        let is_close = pixel.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1);
        assert!(is_close, "{value:?}: {pixel:?} {expected:?}");
    }
    let blend = Blend {
        src_alpha: BlendFactor::Zero,
        ..Blend::new(BlendFactor::One, BlendFactor::One)
    };
    assert_eq!(
        draw(&|context| context.global_composite_blend_func_separate(blend)),
        [102, 0, 51, 102]
    );
}

#[test]
fn hues_go_around() {
    let color = |hue| Color::hsl(hue, 1.0, 0.5);
    let is_close = |a: Color, b: Color| {
        let parts = [(a.r, b.r), (a.g, b.g), (a.b, b.b), (a.a, b.a)];
        parts.iter().all(|(a, b)| (a - b).abs() < 1e-4)
    };
    assert!(is_close(color(0.0), Color::rgb(255, 0, 0)));
    assert!(is_close(color(1.0 / 3.0), Color::rgb(0, 255, 0)));
    assert!(is_close(color(-1.0 / 3.0), Color::rgb(0, 0, 255)));
    let gray = Color::rgb(0, 0, 0).lerp(WHITE, 0.25);
    assert!(is_close(gray, Color::rgbf(0.25, 0.25, 0.25)));
}

#[test]
fn a_canceled_frame_has_no_calls() {
    let mut context = Context::new(Flags::ANTIALIAS);
    context.begin_frame(40.0, 40.0, 1.0);
    everything(&mut context);
    context.cancel_frame();
    assert!(context.end_frame().calls.is_empty());
}
