#![cfg_attr(not(any(test, export_wff)), no_std)]

#[cfg(not(any(test, export_wff)))]
use core::ffi::c_void;
#[cfg(not(any(test, export_wff)))]
use core::panic::PanicInfo;

#[cfg(not(any(test, export_wff)))]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    // Fail fast on ARM instead of spinning indefinitely inside the wallpaper engine.
    #[cfg(target_arch = "arm")]
    unsafe {
        core::arch::asm!("udf #0", options(noreturn))
    }
    #[cfg(not(target_arch = "arm"))]
    loop {}
}

const DIGITS: [u8; 10] = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f];

struct Surface<'a> {
    data: &'a mut [i32],
    stride: usize,
    clip: Option<[usize; 4]>,
}

impl Surface<'_> {
    fn intersects(&self, y: usize, h: usize) -> bool {
        self.clip
            .is_none_or(|[_, top, _, bottom]| top < y + h && y < bottom)
    }
}

fn rect(
    pixels: &mut Surface<'_>,
    width: usize,
    height: usize,
    x: usize,
    y: usize,
    w: usize,
    h: usize,
    color: i32,
) {
    // The target stores RGBA bytes.
    let [a, r, g, b] = color.to_be_bytes();
    let rgba = i32::from_ne_bytes([r, g, b, a]);
    let [l, t, r, b] = pixels.clip.unwrap_or([0, 0, width, height]);
    let left = x.max(l).min(width);
    let right = x.saturating_add(w).min(width).min(r);
    if left >= right {
        return;
    }
    for row in y.max(t)..y.saturating_add(h).min(height).min(b) {
        let start = row * pixels.stride;
        pixels.data[start + left..start + right].fill(rgba);
    }
}

fn draw(
    pixels: &mut Surface<'_>,
    width: usize,
    height: usize,
    hour: u32,
    minute: u32,
    previous: i32,
) {
    if previous < 0 {
        rect(
            pixels,
            width,
            height,
            0,
            0,
            width,
            height,
            0xff000000u32 as i32,
        );
    }
    let scale = (width / 90).max(1);
    let digit_width = 15 * scale;
    let gap = 4 * scale;
    let thickness = 3 * scale;
    let total_width = 4 * digit_width + 3 * gap + 5 * scale;
    let start_x = width.saturating_sub(total_width) / 2;
    let start_y = height * 32 / 100;
    if !pixels.intersects(start_y, 28 * scale) {
        return;
    }
    let values = [hour / 10, hour % 10, minute / 10, minute % 10];
    let old = previous.max(0) as u32;
    let prior = [old / 600, old / 60 % 10, old % 60 / 10, old % 10];
    for (index, value) in values.iter().enumerate() {
        let before = if previous < 0 {
            0
        } else {
            DIGITS[prior[index] as usize]
        };
        let after = DIGITS[*value as usize];
        if before == after {
            continue;
        }
        let x = start_x + index * (digit_width + gap) + if index >= 2 { 5 * scale } else { 0 };
        if pixels
            .clip
            .is_some_and(|[left, _, right, _]| x >= right || x + digit_width <= left)
        {
            continue;
        }
        let y = start_y;
        let segments = [
            (x + thickness, y, digit_width - 2 * thickness, thickness),
            (
                x + digit_width - thickness,
                y + thickness,
                thickness,
                10 * scale,
            ),
            (
                x + digit_width - thickness,
                y + 15 * scale,
                thickness,
                10 * scale,
            ),
            (
                x + thickness,
                y + 25 * scale,
                digit_width - 2 * thickness,
                thickness,
            ),
            (x, y + 15 * scale, thickness, 10 * scale),
            (x, y + thickness, thickness, 10 * scale),
            (
                x + thickness,
                y + 12 * scale,
                digit_width - 2 * thickness,
                thickness,
            ),
        ];
        for (bit, &(sx, sy, sw, sh)) in segments.iter().enumerate() {
            if (before ^ after) & (1 << bit) != 0 {
                let color = if after & (1 << bit) != 0 {
                    0xff50e6a8u32
                } else {
                    0xff000000
                };
                rect(pixels, width, height, sx, sy, sw, sh, color as i32);
            }
        }
    }
    if previous >= 0 {
        return;
    }
    let colon_x = start_x + 2 * (digit_width + gap) - gap / 2;
    rect(
        pixels,
        width,
        height,
        colon_x,
        start_y + 8 * scale,
        2 * scale,
        2 * scale,
        -1,
    );
    rect(
        pixels,
        width,
        height,
        colon_x,
        start_y + 18 * scale,
        2 * scale,
        2 * scale,
        -1,
    );
}

fn glyph(c: char) -> [u8; 7] {
    match c {
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '%' => [25, 26, 2, 4, 8, 11, 19],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'Å' => [4, 0, 14, 17, 31, 17, 17],
        'Ä' => [10, 0, 14, 17, 31, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'Ö' => [10, 0, 14, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        _ => [0; 7],
    }
}

fn text(
    pixels: &mut Surface<'_>,
    width: usize,
    height: usize,
    value: &str,
    y: usize,
    scale: usize,
    color: i32,
) {
    let count = value.chars().count();
    let total = count.saturating_mul(6 * scale).saturating_sub(scale);
    let start = width.saturating_sub(total) / 2;
    for (index, c) in value.chars().enumerate() {
        for (row, bits) in glyph(c).iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    rect(
                        pixels,
                        width,
                        height,
                        start + index * 6 * scale + col * scale,
                        y + row * scale,
                        scale,
                        scale,
                        color,
                    );
                }
            }
        }
    }
}

// Small fixed-capacity formatter: no heap allocation, even for date/heart-rate text.
struct Line {
    bytes: [u8; 48],
    len: usize,
}
impl Line {
    fn new() -> Self {
        Self {
            bytes: [0; 48],
            len: 0,
        }
    }
    fn push(&mut self, value: &str) {
        if self.len + value.len() <= self.bytes.len() {
            self.bytes[self.len..self.len + value.len()].copy_from_slice(value.as_bytes());
            self.len += value.len();
        }
    }
    fn number(&mut self, value: u32) {
        if value >= 10 {
            self.number(value / 10);
        }
        self.push(core::str::from_utf8(&[b'0' + (value % 10) as u8]).unwrap_or(""));
    }
    fn value(&self) -> &str {
        core::str::from_utf8(&self.bytes[..self.len]).unwrap_or("")
    }
}

fn details(
    pixels: &mut Surface<'_>,
    width: usize,
    height: usize,
    month: usize,
    day: u32,
    weekday: usize,
    bpm: u32,
    age: u32,
    ambient: bool,
    full: bool,
    pulse_changed: bool,
    age_changed: bool,
) {
    let days = ["SÖN", "MÅN", "TIS", "ONS", "TOR", "FRE", "LÖR"];
    let months = [
        "JAN", "FEB", "MAR", "APR", "MAJ", "JUN", "JUL", "AUG", "SEP", "OKT", "NOV", "DEC",
    ];
    let scale = (width / 160).max(1);
    let muted = 0xff9caab5u32 as i32;
    if full && pixels.intersects(height * 21 / 100, 7 * scale) {
        let mut date = Line::new();
        date.push(days[weekday]);
        date.push(" ");
        date.number(day);
        date.push(" ");
        date.push(months[month - 1]);
        text(
            pixels,
            width,
            height,
            date.value(),
            height * 21 / 100,
            scale,
            muted,
        );
    }
    if ambient {
        return;
    }
    if (full || pulse_changed) && pixels.intersects(height * 70 / 100, 7 * (scale + 1)) {
        if !full {
            rect(
                pixels,
                width,
                height,
                0,
                height * 70 / 100,
                width,
                7 * (scale + 1),
                0xff000000u32 as i32,
            );
        }
        let mut pulse = Line::new();
        pulse.push("PULS ");
        if bpm == 0 {
            pulse.push("--");
        } else {
            pulse.number(bpm);
        }
        text(
            pixels,
            width,
            height,
            pulse.value(),
            height * 70 / 100,
            scale + 1,
            0xff50e6a8u32 as i32,
        );
    }
    if (full || age_changed)
        && pixels.intersects(height * 80 / 100, 7 * scale.saturating_sub(1).max(1))
    {
        if !full {
            rect(
                pixels,
                width,
                height,
                0,
                height * 80 / 100,
                width,
                7 * scale.saturating_sub(1).max(1),
                0xff000000u32 as i32,
            );
        }
        let mut age_label = Line::new();
        if bpm == 0 {
            age_label.push("INVÄNTAR MÄTNING");
        } else {
            if age >= 999 {
                age_label.push("ÖVER ");
            }
            age_label.number(age);
            age_label.push(" MIN SEDAN");
        }
        text(
            pixels,
            width,
            height,
            age_label.value(),
            height * 80 / 100,
            scale.saturating_sub(1).max(1),
            muted,
        );
    }
    if !full {
        return;
    }
    #[cfg(not(any(direct_surface, test)))]
    text(
        pixels,
        width,
        height,
        "RUST TEST",
        height * 13 / 100,
        scale.saturating_sub(1).max(1),
        muted,
    );
}

#[cfg(any(direct_surface, test))]
include!("window.rs");

#[cfg(not(any(test, direct_surface, export_wff)))]
#[repr(C)]
#[derive(Default)]
struct BitmapInfo {
    width: u32,
    height: u32,
    stride: u32,
    format: i32,
    flags: u32,
}

#[cfg(not(any(test, direct_surface, export_wff)))]
#[link(name = "jnigraphics")]
extern "C" {
    fn AndroidBitmap_getInfo(env: *mut c_void, bitmap: *mut c_void, info: *mut BitmapInfo) -> i32;
    fn AndroidBitmap_lockPixels(env: *mut c_void, bitmap: *mut c_void, data: *mut *mut i32) -> i32;
    fn AndroidBitmap_unlockPixels(env: *mut c_void, bitmap: *mut c_void) -> i32;
}

#[cfg(not(any(test, direct_surface, export_wff)))]
#[no_mangle]
pub unsafe extern "system" fn Java_dev_watch8_rustprobe_RustClock_render(
    env: *mut c_void,
    _: *mut c_void,
    bitmap: *mut c_void,
    hour: i32,
    minute: i32,
    month: i32,
    day: i32,
    weekday: i32,
    bpm: i32,
    age: i32,
    ambient: u8,
    previous: i32,
    pulse_changed: u8,
    age_changed: u8,
) -> u8 {
    if env.is_null()
        || bitmap.is_null()
        || !(0..24).contains(&hour)
        || !(0..60).contains(&minute)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..7).contains(&weekday)
        || !(0..=300).contains(&bpm)
        || !(0..=999).contains(&age)
    {
        return 0;
    }
    let mut info = BitmapInfo::default();
    const RGBA_8888: i32 = 1;
    if AndroidBitmap_getInfo(env, bitmap, &mut info) != 0
        || info.format != RGBA_8888
        || !(1..=2048).contains(&info.width)
        || !(1..=2048).contains(&info.height)
        || info.stride % 4 != 0
        || !(info.width * 4..=16384).contains(&info.stride)
    {
        return 0;
    }
    let mut ptr = core::ptr::null_mut();
    if AndroidBitmap_lockPixels(env, bitmap, &mut ptr) != 0 {
        return 0;
    }
    let valid = !ptr.is_null() && ptr.is_aligned();
    if valid {
        let (width, height, stride) = (
            info.width as usize,
            info.height as usize,
            info.stride as usize / 4,
        );
        // Only borrow the locked bitmap during this call. Padding after the last row is excluded.
        let data = core::slice::from_raw_parts_mut(ptr, (height - 1) * stride + width);
        let mut pixels = Surface {
            clip: None,
            data,
            stride,
        };
        // Use full frames on small or non-square surfaces where bands could overlap.
        let prior = if width == height && width >= 320 && (0..1440).contains(&previous) {
            previous
        } else {
            -1
        };
        draw(
            &mut pixels,
            width,
            height,
            hour as u32,
            minute as u32,
            prior,
        );
        details(
            &mut pixels,
            width,
            height,
            month as usize,
            day as u32,
            weekday as usize,
            bpm as u32,
            age as u32,
            ambient != 0,
            prior < 0,
            pulse_changed != 0,
            age_changed != 0,
        );
    }
    (AndroidBitmap_unlockPixels(env, bitmap) == 0 && valid) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incremental_matches_full_day_and_pulse_changes() {
        for w in [320, 480] {
            let mut a = vec![0; w * w];
            let mut b = a.clone();
            let mut last = -1;
            let (mut old_bpm, mut old_age) = (0, 0);
            for t in 0..=1440 {
                let m = t % 1440;
                for bpm in [0, 75, 120, 99, 99] {
                    let age = if bpm == 0 { 0 } else { t.min(999) };
                    for (data, prev) in [(&mut a, last), (&mut b, -1)] {
                        let p = &mut Surface {
                            clip: None,
                            data,
                            stride: w,
                        };
                        draw(p, w, w, m / 60, m % 60, prev);
                        details(
                            p,
                            w,
                            w,
                            12,
                            13,
                            0,
                            bpm,
                            age,
                            false,
                            prev < 0,
                            bpm != old_bpm,
                            age != old_age || (bpm == 0) != (old_bpm == 0),
                        );
                    }
                    assert!(a == b, "minute {m} bpm {bpm}");
                    last = m as i32;
                    (old_bpm, old_age) = (bpm, age);
                }
            }
        }
    }

    #[test]
    fn bitmap_uses_rgba_and_skips_padding_even_with_no_final_padding() {
        let mut data = [123; 8];
        let mut pixels = Surface {
            clip: None,
            data: &mut data,
            stride: 5,
        };
        rect(&mut pixels, 3, 2, 0, 0, 3, 2, 0xff50e6a8u32 as i32);
        let green = i32::from_ne_bytes([0x50, 0xe6, 0xa8, 0xff]);
        assert_eq!(data, [green, green, green, 123, 123, green, green, green]);
    }

    #[test]
    fn swedish_labels_and_numbers_fit_without_losing_utf8() {
        let mut line = Line::new();
        line.push("MÅN ");
        line.number(31);
        line.push(" DEC");
        assert_eq!(line.value(), "MÅN 31 DEC");
        for letter in "MÅN SÖN LÖR INVÄNTAR MÄTNING".chars().filter(|c| *c != ' ') {
            assert_ne!(glyph(letter), [0; 7], "Missing glyph: {letter}");
        }
    }

    #[test]
    fn rendering_clips_to_surface_and_preserves_surrounding_memory() {
        for size in [1, 16, 320, 480] {
            let mut buffer = vec![0x12345678; size * size + 2];
            let pixels = &mut Surface {
                clip: None,
                data: &mut buffer[1..size * size + 1],
                stride: size,
            };
            for &(hour, minute, month, day, weekday, bpm, age) in
                &[(0, 0, 1, 1, 1, 0, 0), (23, 59, 12, 31, 0, 300, 999)]
            {
                draw(pixels, size, size, hour, minute, -1);
                details(
                    pixels, size, size, month, day, weekday, bpm, age, false, true, true, true,
                );
            }
            assert_eq!(buffer[0], 0x12345678);
            assert_eq!(buffer[size * size + 1], 0x12345678);
        }
    }
}

#[cfg(export_wff)]
include!("../wff/export.rs");
