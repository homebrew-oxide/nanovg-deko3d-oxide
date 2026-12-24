// SPDX-License-Identifier: MIT
// Copyright (c) 2017 Sean Barrett

use stb_image::{Error, Image, load};

/// Joins values of different types to the bytes of a file.
macro_rules! file {
    ($($part:expr),* $(,)?) => {{
        let mut file = Vec::new();
        $(file.extend_from_slice(&$part[..]);)*
        file
    }};
}

const RED: [u8; 4] = [0xFF, 0, 0, 0xFF];
const GREEN: [u8; 4] = [0, 0xFF, 0, 0xFF];
const BLUE: [u8; 4] = [0, 0, 0xFF, 0xFF];
const WHITE: [u8; 4] = [0xFF; 4];

#[track_caller]
fn check(file: &[u8], width: u32, height: u32, pixels: &[[u8; 4]]) {
    let expected = Image {
        width,
        height,
        pixels: pixels.concat(),
    };
    assert_eq!(load(file), Ok(expected));
}

fn png_chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let length = (data.len() as u32).to_be_bytes();
    // The checksum is not checked.
    file![length, kind, data, [0; 4]]
}

/// `rows` has the number of a filter in front of each row.
fn png([width, height]: [u8; 2], format: [u8; 5], chunks: &[Vec<u8>], rows: &[u8]) -> Vec<u8> {
    let length = rows.len() as u16;
    file![
        b"\x89PNG\r\n\x1a\n",
        png_chunk(b"IHDR", &file![[0, 0, 0, width, 0, 0, 0, height], format]),
        chunks.concat(),
        png_chunk(
            b"IDAT",
            &file![
                [0x78, 0x01, 1],
                length.to_le_bytes(),
                (!length).to_le_bytes(),
                rows
            ]
        ),
        png_chunk(b"IEND", &[]),
    ]
}

fn png_filters() -> Vec<u8> {
    let rows = [
        [0, 10, 20, 30, 40, 50, 60],
        [1, 10, 20, 30, 40, 50, 60],
        [2, 1, 2, 3, 4, 5, 6],
        [3, 1, 2, 3, 4, 5, 6],
        [4, 1, 2, 3, 4, 5, 6],
    ];
    png([2, 5], [8, 2, 0, 0, 0], &[], rows.as_flattened())
}

fn png_palette() -> Vec<u8> {
    let palette = png_chunk(b"PLTE", &[0xFF, 0, 0, 0, 0xFF, 0, 0, 0, 0xFF]);
    let alpha = png_chunk(b"tRNS", &[0xFF, 0x80]);
    png(
        [5, 1],
        [2, 3, 0, 0, 0],
        &[palette, alpha],
        &[0, 0b00_01_10_01, 0b00_000000],
    )
}

fn png_interlaced() -> Vec<u8> {
    // Three passes have pixels: 0,0 then 2,0 and 0,2 and 2,2, then the odd columns and rows.
    let rows = [
        [0, 1].as_slice(),
        &[0, 3],
        &[0, 7, 9],
        &[0, 2],
        &[0, 8],
        &[0, 4, 5, 6],
    ];
    png([3, 3], [8, 0, 0, 0, 1], &[], &rows.concat())
}

fn jpeg() -> Vec<u8> {
    file![
        [0xFF, 0xD8, 0xFF, 0xDB, 0, 67, 0],
        [8; 64],
        [0xFF, 0xC0, 0, 11, 8, 0, 3, 0, 5, 1, 1, 0x11, 0],
        // The code 0 is a difference of 0, and 10 is one with four bits.
        [0xFF, 0xC4, 0, 21, 0x00, 1, 1],
        [0; 14],
        [0, 4],
        // The code 0 is the end of the block.
        [0xFF, 0xC4, 0, 20, 0x10, 1],
        [0; 15],
        [0],
        [0xFF, 0xDA, 0, 8, 1, 1, 0x00, 0, 63, 0],
        [0b10_1010_0_1, 0xFF, 0xD9],
    ]
}

fn bmp() -> Vec<u8> {
    file![
        b"BM",
        70u32.to_le_bytes(),
        [0; 4],
        54u32.to_le_bytes(),
        40u32.to_le_bytes(),
        2u32.to_le_bytes(),
        2u32.to_le_bytes(),
        [1, 0, 24, 0],
        [0; 24],
        // The lowest row comes first, and rows have a multiple of four bytes.
        [0xFF, 0, 0, 0xFF, 0xFF, 0xFF, 0, 0],
        [0, 0, 0xFF, 0, 0xFF, 0, 0, 0],
    ]
}

fn gif() -> Vec<u8> {
    let mut bits = 0u32;
    let mut position = 0;
    // The code gets longer after the table has eight entries.
    for (code, length) in [(4, 3), (0, 3), (1, 3), (1, 3), (0, 4), (5, 4)] {
        bits |= code << position;
        position += length;
    }
    file![
        b"GIF89a",
        [2, 0, 2, 0, 0x80, 0, 0],
        [0xFF, 0, 0, 0, 0, 0xFF],
        [0x2C, 0, 0, 0, 0, 2, 0, 2, 0, 0],
        [2, 3],
        bits.to_le_bytes()[..3],
        [0, 0x3B],
    ]
}

fn psd() -> Vec<u8> {
    file![
        b"8BPS",
        [0, 1],
        [0; 6],
        [0, 3, 0, 0, 0, 1, 0, 0, 0, 4, 0, 8, 0, 3],
        [0; 12],
        // Compressed, with the lengths of the rows.
        [0, 1, 0, 0, 0, 0, 0, 0],
        [0, 0xFF, 0xFE, 0],
        [0, 0, 0, 0xFF, 0xFF, 0],
        [0xFF, 0, 1, 0xFF, 0xFF],
    ]
}

fn pnm() -> Vec<u8> {
    file![
        b"P6 # a comment\n2# another one\n1\n255\n",
        [0xFF, 0, 0, 0, 0, 0xFF]
    ]
}

fn hdr() -> Vec<u8> {
    file![
        b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 1 +X 2\n",
        // 1.0 and 0.25 with the shared exponent.
        [128, 128, 0, 129, 128, 0, 0, 127],
    ]
}

fn tga() -> Vec<u8> {
    file![
        [0, 0, 10],
        [0; 9],
        [3, 0, 2, 0, 24, 0],
        // Four times the same pixel, then two different ones.
        [0x83, 0, 0, 0xFF, 0x01, 0, 0xFF, 0, 0xFF, 0, 0],
    ]
}

fn pic() -> Vec<u8> {
    file![
        [0x53, 0x80, 0xF6, 0x34],
        [0; 84],
        b"PICT",
        [0, 2, 0, 2],
        [0; 8],
        // One packet with red, green and blue, compressed.
        [0, 8, 2, 0xE0],
        // Two times the same pixel, then two different ones.
        [129, 0, 0xFF, 0],
        [1, 0xFF, 0, 0, 0, 0, 0xFF],
    ]
}

#[test]
fn png_rows_have_filters() {
    let pixels = [
        [10, 20, 30, 0xFF],
        [40, 50, 60, 0xFF],
        [10, 20, 30, 0xFF],
        [50, 70, 90, 0xFF],
        [11, 22, 33, 0xFF],
        [54, 75, 96, 0xFF],
        // The mean of the left one and the one above.
        [6, 13, 19, 0xFF],
        [34, 49, 63, 0xFF],
        // The best guess of left, above, and above left.
        [7, 15, 22, 0xFF],
        [38, 54, 69, 0xFF],
    ];
    check(&png_filters(), 2, 5, &pixels);
}

#[test]
fn png_palettes_have_alpha() {
    let half = [0, 0xFF, 0, 0x80];
    check(&png_palette(), 5, 1, &[RED, half, BLUE, half, RED]);
}

#[test]
fn png_can_be_interlaced() {
    let pixels = [1, 2, 3, 4, 5, 6, 7, 8, 9].map(|gray| [gray, gray, gray, 0xFF]);
    check(&png_interlaced(), 3, 3, &pixels);
}

#[test]
fn png_colors_can_be_transparent() {
    let key = png_chunk(b"tRNS", &[0, 7]);
    let file = png([2, 1], [8, 0, 0, 0, 0], &[key], &[0, 7, 8]);
    check(&file, 2, 1, &[[7, 7, 7, 0], [8, 8, 8, 0xFF]]);
}

#[test]
fn jpeg_has_blocks() {
    check(&jpeg(), 5, 3, &[[138, 138, 138, 0xFF]; 15]);
}

#[test]
fn other_formats() {
    check(&bmp(), 2, 2, &[RED, GREEN, BLUE, WHITE]);
    check(&gif(), 2, 2, &[RED, BLUE, BLUE, RED]);
    check(&psd(), 4, 1, &[RED, GREEN, BLUE, BLUE]);
    check(&pnm(), 2, 1, &[RED, BLUE]);
    check(&hdr(), 2, 1, &[[0xFF, 0xFF, 0, 0xFF], [136, 0, 0, 0xFF]]);
    check(&tga(), 3, 2, &[RED, GREEN, BLUE, RED, RED, RED]);
    check(&pic(), 2, 2, &[GREEN, GREEN, RED, BLUE]);
}

#[test]
fn broken_files_do_not_panic() {
    // Each file, and where its size is. A larger one is valid, but needs much time.
    let files = [
        (png_filters(), 16..24),
        (png_palette(), 16..24),
        (png_interlaced(), 16..24),
        (jpeg(), 74..78),
        (bmp(), 18..26),
        (gif(), 6..10),
        (psd(), 14..22),
        (pnm(), 0..34),
        (hdr(), 35..45),
        (tga(), 12..16),
        (pic(), 92..96),
    ];
    for (file, size) in files {
        for length in 0..file.len() {
            let _ = load(&file[..length]);
        }
        for index in (0..file.len()).filter(|index| !size.contains(index)) {
            for bit in 0..8 {
                let mut file = file.clone();
                file[index] ^= 1 << bit;
                let _ = load(&file);
            }
        }
    }
}

#[test]
fn errors() {
    assert_eq!(load(b""), Err(Error::UnknownType));
    assert_eq!(load(b"hello"), Err(Error::UnknownType));
    let file = png([2, 2], [8, 0, 0, 0, 0], &[], &[0, 1, 2]);
    assert!(matches!(load(&file), Err(Error::Corrupt(_))));
    let file = png([1, 1], [16, 0, 0, 0, 0], &[], &[0, 1, 2]);
    assert!(matches!(load(&file), Err(Error::Unsupported(_))));
    assert_eq!(
        load(b"P5 60000 60000 255\n"),
        Err(Error::TooLarge),
        "more than the limit"
    );
}
