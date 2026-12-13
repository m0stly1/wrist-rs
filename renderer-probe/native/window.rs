// The Java engine owns the Surface. A window reference is held only during a frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug)]
struct Bounds {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[cfg(not(test))]
#[repr(C)]
struct Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut i32,
    reserved: [u32; 6],
}
#[cfg(not(test))]
#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_getWidth(win: *mut c_void) -> i32;
    fn ANativeWindow_getHeight(win: *mut c_void) -> i32;
    fn ANativeWindow_lock(win: *mut c_void, buf: *mut Buffer, dirty: *mut Bounds) -> i32;
    fn ANativeWindow_unlockAndPost(win: *mut c_void) -> i32;
    fn ANativeWindow_release(win: *mut c_void);
}

const GREEN: i32 = 0xff50e6a8u32 as i32;
const BLACK: i32 = 0xff000000u32 as i32;

#[derive(Clone, Copy)]
struct Frame {
    time: i32,
    month: i32,
    day: i32,
    weekday: i32,
    bpm: i32,
    age: i32,
    battery: i32,
    steps: i32,
    ambient: bool,
    prior: i32,
    pulse: bool,
    elapsed: bool,
    header: bool,
}
impl Frame {
    #[cfg(not(test))]
    fn blank() -> Self {
        Frame {
            time: 0,
            month: 1,
            day: 1,
            weekday: 0,
            bpm: 0,
            age: 0,
            battery: -1,
            steps: -1,
            ambient: false,
            prior: -1,
            pulse: false,
            elapsed: false,
            header: false,
        }
    }
    fn valid(self) -> bool {
        (0..1440).contains(&self.time)
            && (1..=12).contains(&self.month)
            && (1..=31).contains(&self.day)
            && (0..7).contains(&self.weekday)
            && (0..=300).contains(&self.bpm)
            && (0..=999).contains(&self.age)
            && (-1..=100).contains(&self.battery)
            && (-1..1440).contains(&self.prior)
    }
    fn damage(self, w: i32, h: i32) -> Bounds {
        let all = Bounds {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        };
        if self.prior < 0 || w != h || w < 320 {
            return all;
        }
        let mut b = Bounds {
            left: w,
            top: h,
            right: 0,
            bottom: 0,
        };
        if self.time != self.prior {
            let scale = w / 90;
            let x = (w - 77 * scale) / 2;
            let values = |t: i32| [t / 600, t / 60 % 10, t % 60 / 10, t % 10];
            for i in 0..4 {
                if values(self.prior)[i] != values(self.time)[i] {
                    let left = x + (19 * i as i32 + if i >= 2 { 5 } else { 0 }) * scale;
                    b.left = b.left.min(left);
                    b.right = left + 15 * scale;
                }
            }
            b.top = h * 32 / 100;
            b.bottom = b.top + 28 * scale;
        }
        if self.pulse || self.elapsed {
            b.left = 0;
            b.right = w;
            b.top = b.top.min(if self.pulse {
                h * 70 / 100
            } else {
                h * 80 / 100
            });
            b.bottom = if self.elapsed {
                h * 80 / 100 + 7 * (w / 160 - 1).max(1)
            } else {
                h * 70 / 100 + 7 * (w / 160 + 1)
            };
        }
        if self.header && !self.ambient {
            b.left = 0;
            b.right = w;
            let y = h * 13 / 100;
            b.top = b.top.min(y);
            b.bottom = b.bottom.max(y + 7 * (w / 200).max(1));
        }
        if b.right <= b.left || b.bottom <= b.top {
            all
        } else {
            b
        }
    }
    fn paint(self, p: &mut Surface<'_>, w: usize, h: usize, full: bool) {
        draw(
            p,
            w,
            h,
            self.time as u32 / 60,
            self.time as u32 % 60,
            if full { -1 } else { self.prior },
        );
        details(
            p,
            w,
            h,
            self.month as usize,
            self.day as u32,
            self.weekday as usize,
            self.bpm as u32,
            self.age as u32,
            self.ambient,
            full,
            self.pulse,
            self.elapsed,
        );
        if full && !self.ambient && p.intersects(h * 13 / 100, 7 * (w / 200).max(1)) {
            let mut line = Line::new();
            if self.battery >= 0 {
                line.number(self.battery as u32);
                line.push("%");
            }
            if self.steps >= 0 {
                line.push("  ");
                line.number(self.steps as u32);
                line.push(" STEG");
            }
            text(p, w, h, line.value(), h * 13 / 100, (w / 200).max(1), GREEN);
        }
    }
}

include!("schedule.rs");
mod readings;
include!("meter.rs");

fn menu(p: &mut Surface<'_>, w: usize, h: usize) {
    rect(p, w, h, 0, 0, w, h, BLACK);
    let scale = (w / 140).max(1);
    text(p, w, h, "RUST", h / 10, scale, GREEN);
    for (i, label) in ["STEG + HÖJD", "HÄLSA", "TIMER", "LARM", "KOMPASS"]
        .iter()
        .enumerate()
    {
        let y = h * (23 + i * 14) / 100;
        rect(
            p,
            w,
            h,
            w / 5,
            y - h / 18,
            w * 3 / 5,
            h / 9,
            if i == 0 { GREEN } else { 0xff102a25u32 as i32 },
        );
        text(
            p,
            w,
            h,
            label,
            y.saturating_sub(7 * scale / 2),
            scale,
            if i == 0 { BLACK } else { -1 },
        );
    }
}
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_Menu_hit(
    _: usize,
    _: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> i32 {
    if !(1..=4096).contains(&w) || !(1..=4096).contains(&h) || x < w / 5 || x >= w / 5 + w * 3 / 5 {
        return -1;
    }
    (0..5)
        .find(|i| {
            let top = h * (23 + i * 14) / 100 - h / 18;
            y >= top && y < top + h / 9
        })
        .unwrap_or(-1)
}

fn age(now: i64, measured: i64) -> i32 {
    if measured <= 0 || measured > now {
        -1
    } else {
        ((now - measured).min(59940000) as i32) / 60000
    }
}

// Upper word: pulse age, lower word: daily total. -1 denotes no usable value.
fn health_values(
    now: i64,
    midnight_local: i64,
    measured: i64,
    stamp: i64,
    stamp_offset: i32,
    count: i32,
) -> i64 {
    let daily = if stamp > 0
        && stamp <= now
        && count >= 0
        // Local midnight expressed on the local timeline, including on DST days.
        && (0..86_400_000).contains(&stamp.saturating_add(stamp_offset as i64).saturating_sub(midnight_local))
    {
        count
    } else {
        -1
    };
    pair(age(now, measured) as u32, daily as u32)
}
#[cfg(test)]
#[test]
fn daily_rollover_and_dst() {
    let health = health_values;
    let hour = 3600000;
    let today = 86400000i64 * 20500;
    let read = |now, off, stamp, prev| {
        let local: i64 = now + off as i64;
        health(
            now,
            local - local.rem_euclid(86400000),
            now - 60000,
            stamp,
            prev,
            1234,
        )
    };
    assert_eq!(read(today, hour, today - 3600001, hour) as i32, -1);
    assert_eq!(read(today, hour, today - 3600000, hour) as i32, 1234);
    assert_eq!(
        read(today + 7200000, hour * 2, today - 3400000, hour) as i32,
        1234
    );
    assert_eq!(
        read(today + 7200000, hour, today - 5400000, hour * 2) as i32,
        1234
    );
    assert_eq!(read(today, 0, today + 1, 0) as i32, -1);
    assert_eq!(read(today, 0, today, 0) >> 32, 1);
}

#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "system" fn Java_dev_watch8_surface_Menu_render(
    env: *mut c_void,
    _: *mut c_void,
    surface: *mut c_void,
) -> i32 {
    post(env, surface, Frame::blank(), true, None)
}

#[cfg(not(test))]
unsafe fn post(
    env: *mut c_void,
    surface: *mut c_void,
    f: Frame,
    show_menu: bool,
    meter: Option<Meter>,
) -> i32 {
    if !f.valid() || surface.is_null() {
        return -1;
    }
    let win = ANativeWindow_fromSurface(env, surface);
    if win.is_null() {
        return -2;
    }
    let w = ANativeWindow_getWidth(win);
    let h = ANativeWindow_getHeight(win);
    if !(1..=2048).contains(&w) || !(1..=2048).contains(&h) {
        ANativeWindow_release(win);
        return -3;
    }
    let requested = f.damage(w, h);
    let mut dirty = requested;
    let mut buf: Buffer = core::mem::zeroed();
    if ANativeWindow_lock(win, &mut buf, &mut dirty) != 0 {
        ANativeWindow_release(win);
        return -4;
    }
    let mut result = -5;
    if (1..=2048).contains(&buf.width)
        && (1..=2048).contains(&buf.height)
        && (buf.width..=8192).contains(&buf.stride)
        && matches!(buf.format, 1 | 2)
        && !buf.bits.is_null()
        && buf.bits.is_aligned()
    {
        let (width, height, stride) =
            (buf.width as usize, buf.height as usize, buf.stride as usize);
        let mut p = Surface {
            clip: None,
            data: core::slice::from_raw_parts_mut(buf.bits, (height - 1) * stride + width),
            stride,
        };
        // Android may return a larger damaged region, or a new buffer with no valid pixels.
        // Recreate all pixels then. Never rely on a prior frame inside the returned region.
        let full = dirty != requested
            || w != buf.width
            || h != buf.height
            || requested
                == Bounds {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
        if let Some(m) = meter {
            m.paint(&mut p, width, height);
        } else if show_menu {
            menu(&mut p, width, height)
        } else if full {
            f.paint(&mut p, width, height, true)
        } else {
            // Contents inside damage are undefined even when the bounds match.
            // Recompose every intersecting element, clipped to those bounds.
            p.clip = Some([
                dirty.left as usize,
                dirty.top as usize,
                dirty.right as usize,
                dirty.bottom as usize,
            ]);
            f.paint(&mut p, width, height, true)
        }
        result = if full { 1 } else { 2 };
    }
    if ANativeWindow_unlockAndPost(win) != 0 {
        result = -6
    }
    ANativeWindow_release(win);
    result
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    #[test]
    fn discarded_region_rebuilt_for_full_day() {
        for w in [320usize, 480] {
            let stride = w + 3;
            let mut a = vec![42; w * stride];
            let mut b = a.clone();
            for minute in 0..=1440 {
                let f = Frame {
                    time: minute % 1440,
                    month: 12,
                    day: 13,
                    weekday: 0,
                    bpm: if minute % 8 < 4 { 75 } else { 112 },
                    age: minute % 5,
                    battery: 76,
                    steps: 1357,
                    ambient: false,
                    prior: minute - 1,
                    pulse: minute % 4 == 0,
                    elapsed: true,
                    header: false,
                };
                assert!(f.valid());
                let d = f.damage(w as i32, w as i32);
                for y in d.top..d.bottom {
                    let i = y as usize * stride;
                    a[i + d.left as usize..i + d.right as usize].fill(777);
                }
                let clip = Some([
                    d.left as usize,
                    d.top as usize,
                    d.right as usize,
                    d.bottom as usize,
                ]);
                f.paint(
                    &mut Surface {
                        data: &mut a,
                        stride,
                        clip,
                    },
                    w,
                    w,
                    true,
                );
                f.paint(
                    &mut Surface {
                        data: &mut b,
                        stride,
                        clip: None,
                    },
                    w,
                    w,
                    true,
                );
                assert!(a == b, "minute {minute} at {w}");
            }
            menu(
                &mut Surface {
                    data: &mut a,
                    stride,
                    clip: None,
                },
                w,
                w,
            );
            assert!(a.chunks(stride).all(|row| row[w..] == [42; 3]));
        }
    }
    #[test]
    fn pulse_age_and_targets() {
        assert_eq!(age(9, 10), -1);
        assert_eq!(age(61000, 1000), 1);
        assert_eq!(age(i64::MAX, 1), 999);
        for i in 0..5 {
            assert_eq!(
                Java_dev_watch8_surface_Menu_hit(0, 0, 240, 480 * (23 + i * 14) / 100, 480, 480),
                i
            );
        }
        assert_eq!(
            Java_dev_watch8_surface_Menu_hit(0, 0, 20, 120, 480, 480),
            -1
        );
    }
}

// Health Services may repeat the daily total in many batches. Persist it only
// when it changes or belongs to a new local day. A fresh pulse keeps its time
// even when its value is unchanged. Recover when the wall clock moved back.
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_HeartRateService_changes(
    _: usize,
    _: usize,
    now: i64,
    midnight: i64,
    old_pulse: i64,
    pulse: i64,
    bpm: i32,
    old_step_time: i64,
    step_time: i64,
    old_steps: i32,
    steps: i32,
) -> i32 {
    let newer = |old: i64, stamp: i64| stamp > 0 && stamp <= now && (old > now || stamp > old);
    let heart = (1..=300).contains(&bpm) && newer(old_pulse, pulse);
    let daily = steps >= 0
        && step_time >= midnight
        && newer(old_step_time, step_time)
        && (old_steps != steps || old_step_time < midnight || old_step_time > now);
    heart as i32 | ((daily as i32) << 1)
}
#[cfg(test)]
#[test]
fn filter_replayed_health_samples() {
    let changes = Java_dev_watch8_surface_HeartRateService_changes;
    assert_eq!(changes(0, 0, 500, 200, 300, 400, 75, 300, 400, 20, 20), 1);
    assert_eq!(changes(0, 0, 500, 200, 300, 300, 75, 100, 400, 0, 0), 2);
    assert_eq!(changes(0, 0, 500, 200, 300, 501, 75, 300, 400, 20, 21), 2);
    assert_eq!(changes(0, 0, 500, 200, 300, 400, 301, 100, 199, 20, 21), 0);
    assert_eq!(changes(0, 0, 500, 200, 600, 400, 75, 600, 400, 20, 20), 3);
}
