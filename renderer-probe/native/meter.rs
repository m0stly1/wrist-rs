// Both words are owned by one activity. No native handles, allocation or global listeners.
// High 32 bits hold the reference, low 32 bits the latest value.
fn pair(first: u32, last: u32) -> i64 {
    ((first as i64) << 32) | last as i64
}
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_Meter_step(
    _: usize,
    _: usize,
    state: i64,
    sample: f32,
) -> i64 {
    if !sample.is_finite() || sample < 0. || sample >= 2147483648.0 {
        return state;
    }
    let current = sample as u32;
    let base = if state < 0 || current < state as u32 {
        current
    } else {
        (state >> 32) as u32
    };
    pair(base, current)
}
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_Meter_pressure(
    _: usize,
    _: usize,
    state: i64,
    sample: f32,
) -> i64 {
    if !(300.0..=1100.0).contains(&sample) {
        return state;
    }
    if state == 0 {
        return pair(sample.to_bits(), sample.to_bits());
    }
    let prev = f32::from_bits(state as u32);
    // Damp barometer jitter without retaining a history buffer.
    let filtered = prev + (sample - prev) * 0.4;
    pair((state >> 32) as u32, filtered.to_bits())
}

const UNKNOWN: i32 = i32::MIN;
#[derive(Clone, Copy, PartialEq, Debug)]
struct Meter {
    steps: i32,
    metres: i32,
}
impl Meter {
    fn new(steps: i64, pressure: i64) -> Self {
        let h = readings::height(
            f32::from_bits((pressure >> 32) as u32),
            f32::from_bits(pressure as u32),
        );
        let metres = if !h.is_finite() {
            UNKNOWN
        } else if h < 0. {
            (h - 0.5) as i32
        } else {
            (h + 0.5) as i32
        };
        Self {
            steps: readings::delta((steps >> 32) as i32, steps as i32),
            metres,
        }
    }
    fn paint(self, p: &mut Surface<'_>, w: usize, h: usize) {
        rect(p, w, h, 0, 0, w, h, BLACK);
        let small = (w / 160).max(1);
        let mut steps = Line::new();
        if self.steps < 0 {
            steps.push("--")
        } else {
            steps.number(self.steps as u32)
        }
        let mut altitude = Line::new();
        if self.metres == UNKNOWN {
            altitude.push("--")
        } else {
            if self.metres < 0 {
                altitude.push("-")
            } else if self.metres > 0 {
                altitude.push("+")
            }
            altitude.number(self.metres.unsigned_abs());
        }
        altitude.push(" M");
        let grey = 0xffa1b3bau32 as i32;
        text(p, w, h, "STEG SEDAN START", h * 14 / 100, small, grey);
        text(
            p,
            w,
            h,
            steps.value(),
            h * 24 / 100,
            (w / 53)
                .max(1)
                .min((w * 3 / 4 / (6 * steps.value().len())).max(1)),
            GREEN,
        );
        rect(p, w, h, w / 4, h * 44 / 100, w / 2, 2, 0xff26443cu32 as i32);
        text(p, w, h, "HÖJDSKILLNAD", h * 50 / 100, small, grey);
        text(p, w, h, altitude.value(), h * 59 / 100, (w / 58).max(1), -1);
        rect(
            p,
            w,
            h,
            w / 4,
            h * 77 / 100,
            w / 2,
            h / 10,
            0xff14352du32 as i32,
        );
        text(p, w, h, "NOLLSTÄLL", h * 80 / 100, small, GREEN);
    }
}
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "system" fn Java_dev_watch8_surface_Meter_render(
    env: *mut c_void,
    _: *mut c_void,
    surface: *mut c_void,
    steps: i64,
    pressure: i64,
    old_steps: i64,
    old_pressure: i64,
    force: u8,
) -> i32 {
    let m = Meter::new(steps, pressure);
    if force == 0 && m == Meter::new(old_steps, old_pressure) {
        return 0;
    }
    let full = Frame {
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
    };
    post(env, surface, full, false, Some(m))
}
#[cfg(test)]
#[test]
fn meter_session() {
    let step = Java_dev_watch8_surface_Meter_step;
    let press = Java_dev_watch8_surface_Meter_pressure;
    let s = step(0, 0, -1, 1000.);
    let p = press(0, 0, 0, 1000.);
    assert_eq!(
        Meter::new(-1, 0),
        Meter {
            steps: -1,
            metres: UNKNOWN
        }
    );
    assert_eq!(
        Meter::new(s, p),
        Meter {
            steps: 0,
            metres: 0
        }
    );
    let next = step(0, 0, s, 1013.);
    assert_eq!(
        Meter::new(next, press(0, 0, p, 999.)),
        Meter {
            steps: 13,
            metres: 3
        }
    );
    assert_eq!(
        Meter::new(step(0, 0, next, 4.), press(0, 0, p, 1001.)),
        Meter {
            steps: 0,
            metres: -3
        }
    );
    assert_eq!(press(0, 0, p, 0.), p);
    assert_eq!(step(0, 0, s, f32::NAN), s);
    assert_eq!(Meter::new(s, press(0, 0, p, 1000.02)), Meter::new(s, p));
    let mut buffer = vec![42; 483 * 480];
    for frame in [Meter::new(-1, 0), Meter::new(next, p)] {
        frame.paint(
            &mut Surface {
                data: &mut buffer,
                stride: 483,
                clip: None,
            },
            480,
            480,
        );
        assert!(buffer.chunks(483).all(|row| row[480..] == [42; 3]));
    }
}
