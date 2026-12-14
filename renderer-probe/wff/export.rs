// Built with the host compiler. Export the exact pixels of the Surface renderer.
fn main() {
    let mut pixels = vec![0; 480 * 480];
    let mut glyphs = Vec::new();
    for digit in 0..10 {
        let mut frame = Surface {
            data: &mut pixels,
            stride: 480,
            clip: None,
        };
        draw(&mut frame, 480, 480, digit, 0, -1);
        // The second digit starts at 142, the colon at 227.
        let mut bytes = Vec::new();
        for row in frame.data.chunks_exact(480).skip(153).take(140) {
            for pixel in &row[132..227] {
                bytes.extend_from_slice(&pixel.to_le_bytes());
            }
        }
        std::fs::write(format!("digit{digit}.rgba"), &bytes).unwrap();
        glyphs.push(bytes);
    }
    let mut frame = Surface {
        data: &mut pixels,
        stride: 480,
        clip: None,
    };
    draw(&mut frame, 480, 480, 10, 8, -1);
    let mut colon = Vec::new();
    for row in frame.data.chunks_exact(480).skip(153).take(140) {
        for pixel in &row[227..252] {
            colon.extend_from_slice(&pixel.to_le_bytes());
        }
    }
    std::fs::write("colon.rgba", &colon).unwrap();

    // A one-pixel error at a crop boundary can affect only some times.
    // Reassemble every minute and compare the entire time strip with Rust.
    let mut strip = vec![0u8; 405 * 4];
    for minute in 0..1440usize {
        draw(
            &mut frame,
            480,
            480,
            (minute / 60) as u32,
            (minute % 60) as u32,
            -1,
        );
        let parts = [
            &glyphs[minute / 600],
            &glyphs[minute / 60 % 10],
            &colon,
            &glyphs[minute % 60 / 10],
            &glyphs[minute % 10],
        ];
        for (y, row) in frame.data.chunks_exact(480).skip(153).take(140).enumerate() {
            let mut cursor = 0;
            for part in parts {
                let w = part.len() / 140;
                strip[cursor..cursor + w].copy_from_slice(&part[y * w..(y + 1) * w]);
                cursor += w;
            }
            assert!(
                strip
                    .chunks_exact(4)
                    .zip(&row[37..442])
                    .all(|(a, b)| a == b.to_le_bytes()),
                "Clock mismatch at minute {minute}, row {y}"
            );
        }
    }
    println!("Verified all 1440 times against the native renderer");
    draw(&mut frame, 480, 480, 10, 8, -1);
    text(
        &mut frame,
        480,
        480,
        "MÅN 14 DEC",
        100,
        3,
        0xffb5ada4u32 as i32,
    );
    let bytes: Vec<_> = frame.data.iter().flat_map(|p| p.to_le_bytes()).collect();
    std::fs::write("preview.rgba", bytes).unwrap();
}
