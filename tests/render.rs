use cookie_terminal::{Frame, Graphics, Terminal};

#[test]
fn text_has_no_pixel_storage_and_recovers_from_invalid_frames() {
    let mut term = Terminal::new(3, 1, Graphics::Text).unwrap();
    let mut output = String::new();
    let text = Frame {
        codes: &['界' as u32, 0, 'A' as u32],
        fg: &[-1; 3],
        bg: &[-1; 3],
        attrs: &[0; 3],
        mask: &[],
        pixels: &[],
    };
    term.frame(text, true, &mut output).unwrap();
    assert!(output.contains("界A"));
    let invalid = Frame { fg: &[], ..text };
    assert!(term.frame(invalid, false, &mut output).is_err());
    assert!(output.is_empty());
    term.frame(text, false, &mut output).unwrap();
    assert!(output.is_empty());
    let patch = Frame {
        codes: &['界' as u32, 0, 'B' as u32],
        ..text
    };
    term.frame(patch, false, &mut output).unwrap();
    assert!(output.contains("\x1b[1;3H"));
    assert!(output.contains('B') && !output.contains('界'));
}

#[test]
fn bottom_row_does_not_scroll_or_repaint_on_idle() {
    let mode = Graphics::Sixel { cw: 2, ch: 20 };
    assert!(Terminal::new(1, 2, mode).is_err());
    let mut term = Terminal::new(1, 3, mode).unwrap();
    let mut output = String::new();
    let image = Frame {
        codes: &[65, 66, 67],
        fg: &[-1; 3],
        bg: &[-1; 3],
        attrs: &[0; 3],
        mask: &[0, 0, 1],
        pixels: &[0xff0000; 120],
    };
    term.frame(image, true, &mut output).unwrap();
    assert!(output.contains("\x1b[1;1H\x1bP7;1;0q\"1;1;2;60"));
    term.frame(image, false, &mut output).unwrap();
    assert!(output.is_empty());
    let text = Frame {
        mask: &[0; 3],
        ..image
    };
    term.frame(text, false, &mut output).unwrap();
    assert!(output.contains("\x1b[3;1H") && output.contains('C'));
    assert!(!output.contains("\x1bP"));
    term.frame(image, false, &mut output).unwrap();
    assert!(output.contains("\x1bP"));
}

#[test]
fn sixel_delta_repaints_changed_dots_and_restores_all_pixels_on_refresh() {
    let mut term = Terminal::new(1, 1, Graphics::Sixel { cw: 2, ch: 6 }).unwrap();
    let mut out = String::new();
    let image = Frame {
        codes: &[32],
        fg: &[-1],
        bg: &[-1],
        attrs: &[0],
        mask: &[1],
        pixels: &[0xffffff; 12],
    };
    term.frame(image, true, &mut out).unwrap();
    let mut pixels = [0xffffff; 12];
    pixels[11] = 0;
    let changed = Frame { pixels: &pixels, ..image };
    term.frame(changed, false, &mut out).unwrap();
    // Transparent first column, then only the bottom dot painted black.
    assert!(out.contains("\x1bP7;1;0q\"1;1;2;6#0;2;0;0;0?_\x1b\\"));
    term.frame(changed, false, &mut out).unwrap();
    assert!(out.is_empty());
    term.frame(changed, true, &mut out).unwrap();
    assert!(out.contains(";2;100;100;100") && out.contains(";2;0;0;0"));
}

#[test]
fn sixel_deltas_use_actual_palette_colors_and_forget_replaced_cells() {
    let mut term = Terminal::new(2, 1, Graphics::Sixel { cw: 1, ch: 6 }).unwrap();
    let mut out = String::new();
    let image = Frame {
        codes: &[65, 66], fg: &[-1; 2], bg: &[-1; 2], attrs: &[0; 2],
        mask: &[1, 1], pixels: &[0; 12],
    };
    term.frame(image, true, &mut out).unwrap();
    let mut pixels = [0; 12];
    pixels[11] = 1; // 1/255 rounds to the same Sixel percentage as 0.
    term.frame(Frame { pixels: &pixels, ..image }, false, &mut out).unwrap();
    assert!(out.is_empty());
    pixels[11] = 2;
    term.frame(Frame { pixels: &pixels, ..image }, false, &mut out).unwrap();
    assert!(out.contains("\x1b[1;2H") && out.contains(";2;0;0;1_"));
    // The other changed dots still participate in color averaging, even
    // when their resulting color has already been drawn.
    pixels.fill(1);
    term.frame(Frame { pixels: &pixels, ..image }, false, &mut out).unwrap();
    assert!(out.contains(";2;0;0;0?_"));
    term.frame(Frame { mask: &[1, 0], ..image }, false, &mut out).unwrap();
    term.frame(image, false, &mut out).unwrap();
    assert!(out.contains("\x1b[1;2H") && out.contains(";2;0;0;0~"));
    term.frame(image, true, &mut out).unwrap();
    assert!(out.contains(";2;0;0;0~~"));
}

#[test]
fn kitty_crops_moves_and_restores_resident_rgb_tiles() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mut term = Terminal::new(9, 3, Graphics::Kitty { cw: 2, ch: 1, base: 81 }).unwrap();
    let mut out = String::new();
    let mut pixels = [0x123456; 54];
    pixels[25] = 0xabcdef;
    let mut mask = [0; 27];
    mask[12] = 1;
    mask[17] = 1;
    let frame = |mask| Frame {
        codes: &[88; 27], fg: &[-1; 27], bg: &[-1; 27], attrs: &[0; 27], mask, pixels: &pixels,
    };
    term.frame(frame(&mask), true, &mut out).unwrap();
    let rgb = STANDARD.encode([0x12, 0x34, 0x56, 0xab, 0xcd, 0xef]);
    let first = format!("\x1b[2;4H\x1b_Ga=T,q=2,f=24,i=81,s=2,v=1,c=1,r=1,C=1,m=0;{rgb}\x1b\\");
    assert!(out.contains(&first));
    assert!(out.contains("\x1b[2;9H\x1b_Ga=T,q=2,f=24,i=82,"));
    term.frame_with_reuse(frame(&mask), false, &mut out, &mask).unwrap();
    assert!(out.is_empty());

    let mut moved = mask;
    moved[12] = 0;
    moved[19] = 1;
    term.frame_with_reuse(frame(&moved), false, &mut out, &mask).unwrap();
    assert!(out.contains("\x1b[3;2H\x1b_Ga=T,q=2,f=24,i=81,"));
    assert!(!out.contains("i=82,") && !out.contains("a=d,"));
    assert!(out.contains("X"));
    term.frame_with_reuse(frame(&mask), true, &mut out, &mask).unwrap();
    assert!(out.contains(&first) && out.contains("i=82,"));
    term.clear_images();
    term.frame_with_reuse(frame(&mask), false, &mut out, &mask).unwrap();
    assert!(out.contains(&first) && out.contains("i=82,"));
}

#[test]
fn kitty_chunks_preserve_transparency_and_release_only_placed_tiles() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let mode = Graphics::Kitty {
        cw: 10,
        ch: 20,
        base: 79,
    };
    let mut term = Terminal::new(9, 1, mode).unwrap();
    let mut output = String::new();
    let image = Frame {
        codes: &[88; 9],
        fg: &[-1; 9],
        bg: &[-1; 9],
        attrs: &[0; 9],
        mask: &[1, 0, 0, 0, 0, 0, 0, 1, 0],
        pixels: &[0x123456; 1800],
    };
    term.frame(image, true, &mut output).unwrap();
    let mut payload = Vec::new();
    for packet in output.split("\x1b_G").skip(1) {
        let (control, data) = packet
            .split_once("\x1b\\")
            .unwrap()
            .0
            .split_once(';')
            .unwrap();
        assert!(data.len() <= 4096);
        payload.extend(STANDARD.decode(data).unwrap());
        assert_eq!(control.ends_with("m=0"), payload.len() == 6400);
    }
    assert_eq!(payload.len(), 6400);
    for line in payload.chunks_exact(320) {
        assert_eq!(&line[..40], &[0x12, 0x34, 0x56, 255].repeat(10));
        assert!(line[40..280].iter().all(|&x| x == 0));
        assert_eq!(&line[280..], &[0x12, 0x34, 0x56, 255].repeat(10));
    }
    term.frame(image, false, &mut output).unwrap();
    assert!(output.is_empty());
    assert_eq!(term.clear_images(), "\x1b_Ga=d,d=I,i=79,q=2\x1b\\");
    assert!(term.clear_images().is_empty());
    term.frame(image, false, &mut output).unwrap();
    assert!(output.contains("a=T,q=2,f=32,i=79,"));
    term.frame(
        Frame {
            mask: &[0; 9],
            ..image
        },
        false,
        &mut output,
    )
    .unwrap();
    assert!(output.contains("a=d,d=I,i=79,") && output.contains('X'));
    assert!(term.clear_images().is_empty());
}
