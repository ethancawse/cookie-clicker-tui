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
        mask: &[1, 0, 0, 0, 0, 0, 0, 0, 0],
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
        assert!(line[40..].iter().all(|&x| x == 0));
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
