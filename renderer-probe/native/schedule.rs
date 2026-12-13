// The platform supplies timezone offsets at each instant. The renderer works
// with minutes on the local calendar timeline and millisecond sample times.
fn calendar_date(epoch_day: i32) -> (i32, i32, i32) {
    // Split Gregorian years into March-based 400-year cycles. Leap day is
    // always the last day of a year in this representation.
    let day = (epoch_day + 719468).rem_euclid(146097);
    let year = (day - day / 1460 + day / 36524 - day / 146096) / 365;
    let doy = day - (365 * year + year / 4 - year / 100);
    let month = (5 * doy + 2) / 153;
    let date = doy - (153 * month + 2) / 5 + 1;
    ((month + 2) % 12 + 1, date, (epoch_day + 4).rem_euclid(7))
}

// Per-engine cache token, returned to Java only after a successful frame.
// Minute 11 bits, pulse 9, age 10, charge 7, ambient 1, step visibility 1,
// local epoch day 22. Actual step count stays separate to avoid truncation.
#[derive(Clone, Copy)]
struct Snapshot {
    minute: i32,
    day: i32,
    bpm: i32,
    age: i32,
    battery: i32,
    ambient: bool,
    steps: i32,
}
impl Snapshot {
    fn token(self) -> i64 {
        self.minute as i64
            | ((self.bpm as i64) << 11)
            | ((self.age as i64) << 20)
            | (((self.battery + 1) as i64) << 30)
            | ((self.ambient as i64) << 37)
            | (((self.steps >= 0) as i64) << 38)
            | (((self.day + 1_500_000) as i64) << 39)
    }
    fn plan(self, old: i64, previous_steps: i32) -> Option<Frame> {
        let key = self.token();
        let delta = old ^ key;
        let steps_changed = self.steps >= 0 && self.steps != previous_steps;
        if delta == 0 && !steps_changed {
            return None;
        }
        let full = old < 0 || (delta >> 39) != 0 || delta & (1 << 37) != 0;
        let (month, day, weekday) = calendar_date(self.day);
        let old_bpm = (old >> 11) & 511;
        Some(Frame {
            time: self.minute,
            month,
            day,
            weekday,
            bpm: self.bpm,
            age: self.age,
            battery: self.battery,
            steps: self.steps,
            ambient: self.ambient,
            prior: if full { -1 } else { (old & 2047) as i32 },
            pulse: self.bpm as i64 != old_bpm,
            elapsed: (delta >> 20) & 1023 != 0 || (old_bpm == 0) != (self.bpm == 0),
            header: steps_changed || (delta >> 30) & 127 != 0 || delta & (1 << 38) != 0,
        })
    }
}
#[cfg(not(test))]
#[no_mangle]
pub unsafe extern "system" fn Java_dev_watch8_surface_RustClock_update(
    env: *mut c_void,
    _: *mut c_void,
    surface: *mut c_void,
    now: i64,
    local_minute: i32,
    measured: i64,
    bpm: i32,
    stamp: i64,
    offset: i32,
    steps: i32,
    battery: i32,
    ambient: u8,
    previous: i64,
    previous_steps: i32,
) -> i64 {
    let day = local_minute.div_euclid(1440);
    let health = health_values(now, day as i64 * 86400000, measured, stamp, offset, steps);
    let minutes = (health >> 32) as i32;
    let dim = ambient != 0;
    let bpm = if !dim && minutes >= 0 && (1..=300).contains(&bpm) {
        bpm
    } else {
        0
    };
    let snap = Snapshot {
        minute: local_minute.rem_euclid(1440),
        day,
        bpm,
        age: if bpm == 0 { 0 } else { minutes },
        battery: if !dim && (0..=100).contains(&battery) {
            battery
        } else {
            -1
        },
        ambient: dim,
        steps: if dim { -1 } else { health as i32 },
    };
    if let Some(frame) = snap.plan(previous, previous_steps) {
        let result = post(env, surface, frame, false, None);
        if result < 0 {
            return result as i64;
        }
    }
    snap.token()
}

#[test]
fn calendar_cycle() {
    let mut epoch = 0;
    for year in 1970..2370 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        for (m, days) in [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ]
        .iter()
        .enumerate()
        {
            for day in 1..=*days {
                assert_eq!(calendar_date(epoch), (m as i32 + 1, day, (epoch + 4) % 7));
                epoch += 1;
            }
        }
    }
    assert_eq!(calendar_date(-1), (12, 31, 3));
}

#[test]
fn dirty_header_and_mixed_frames() {
    let mut s = Snapshot {
        minute: 660,
        day: 20000,
        bpm: 60,
        age: 0,
        battery: 100,
        ambient: false,
        steps: 999,
    };
    let mut old = -1;
    let mut prev = -1;
    let mut actual = vec![42; 480 * 480];
    let mut expected = actual.clone();
    for i in 0..600 {
        match i % 10 {
            1 => {
                s.steps += 1;
            }
            2 => {
                s.battery -= 1;
            }
            3 => {
                s.minute += 1;
                s.age += 1;
            }
            4 => {
                s.bpm = 0;
                s.age = 0;
            }
            5 => {
                s.bpm = 93;
                s.steps += 1;
            }
            6 => {
                s.steps = -1;
            }
            7 => {
                s.steps = 123456;
            }
            8 => {
                s.day += 1;
            }
            _ => {
                s.minute += 1;
            }
        }
        let f = s.plan(old, prev).unwrap();
        assert!(f.valid());
        let d = f.damage(480, 480);
        if i % 10 == 1 || i % 10 == 2 {
            assert_eq!((d.right - d.left) * (d.bottom - d.top), 6720);
        }
        for y in d.top..d.bottom {
            actual[(480 * y + d.left) as usize..(480 * y + d.right) as usize].fill(42);
        }
        let clip = Some([
            d.left as usize,
            d.top as usize,
            d.right as usize,
            d.bottom as usize,
        ]);
        f.paint(
            &mut Surface {
                data: &mut actual,
                stride: 480,
                clip,
            },
            480,
            480,
            true,
        );
        f.paint(
            &mut Surface {
                data: &mut expected,
                stride: 480,
                clip: None,
            },
            480,
            480,
            true,
        );
        assert!(actual == expected, "frame {i}");
        old = s.token();
        prev = s.steps;
        assert!(s.plan(old, prev).is_none());
    }
}
