// Fixed size RGBA image. The time is the sample's local clock time, not an
// age that would require redrawing the image every minute.
use super::{text, Line, Surface};

const WIDTH: usize = 224;
const HEIGHT: usize = 72;
fn draw_card(pixels: &mut [i32], bpm: i32, minute: i32) {
    let mut surface = Surface {
        data: pixels,
        stride: WIDTH,
        clip: None,
    };
    let mut pulse = Line::new();
    pulse.push("PULS ");
    let valid = (1..=300).contains(&bpm) && (0..1440).contains(&minute);
    if valid {
        pulse.number(bpm as u32);
    } else {
        pulse.push("--");
    }
    text(
        &mut surface,
        WIDTH,
        HEIGHT,
        pulse.value(),
        3,
        4,
        0xff50e6a8u32 as i32,
    );
    if valid {
        let mut stamp = Line::new();
        stamp.push("KL ");
        let (h, m) = (minute as u32 / 60, minute as u32 % 60);
        if h < 10 {
            stamp.push("0");
        }
        stamp.number(h);
        stamp.push(":");
        if m < 10 {
            stamp.push("0");
        }
        stamp.number(m);
        text(
            &mut surface,
            WIDTH,
            HEIGHT,
            stamp.value(),
            44,
            3,
            0xffa4adb5u32 as i32,
        );
    }
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "system" fn Java_dev_watch8_surface_PulseCard_paint(
    env: *const *const usize,
    _: usize,
    out: usize,
    bpm: i32,
    minute: i32,
) -> u8 {
    // JNI GetArrayLength, GetIntArrayElements, ReleaseIntArrayElements.
    type Env = *const *const usize;
    let len: unsafe extern "system" fn(Env, usize) -> i32 = core::mem::transmute(*(*env).add(171));
    if out == 0 || len(env, out) as usize != WIDTH * HEIGHT {
        return 0;
    }
    let get: unsafe extern "system" fn(Env, usize, usize) -> *mut i32 =
        core::mem::transmute(*(*env).add(187));
    let release: unsafe extern "system" fn(Env, usize, *mut i32, i32) =
        core::mem::transmute(*(*env).add(195));
    let ptr = get(env, out, 0);
    if ptr.is_null() {
        return 0;
    }
    // Caller provides a fresh, transparent int[] for every new reading.
    draw_card(
        core::slice::from_raw_parts_mut(ptr, WIDTH * HEIGHT),
        bpm,
        minute,
    );
    release(env, out, ptr, 0);
    1
}

#[test]
fn pulse_card_boundaries() {
    let render = |bpm, t| {
        let mut data = vec![0; WIDTH * HEIGHT];
        draw_card(&mut data, bpm, t);
        data
    };
    let empty = render(0, 0);
    assert_eq!(render(301, 5), empty);
    assert_eq!(render(70, 1440), empty);
    assert!(empty[WIDTH * 40..].iter().all(|&x| x == 0));
    let first = render(75, 0);
    let last = render(75, 1439);
    assert_eq!(&first[..WIDTH * 40], &last[..WIDTH * 40]);
    assert_ne!(&first[WIDTH * 40..], &last[WIDTH * 40..]);
    assert_ne!(render(300, 0), first);
}
