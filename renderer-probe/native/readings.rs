// Return -1 if a new baseline is necessary. A boot change must clear it in the caller.
pub fn delta(base: i32, current: i32) -> i32 {
    if base < 0 || current < base {
        -1
    } else {
        current - base
    }
}

// Short-range relative barometric height in metres. Not height above sea level.
// Expand 44330*(1-(p/p0)^(1/5.255)) around equal pressure.
pub fn height(base: f32, current: f32) -> f32 {
    if !(300.0..=1100.0).contains(&base) || !(300.0..=1100.0).contains(&current) {
        return f32::NAN;
    }
    let x = (current - base) / base;
    if !(-0.05..=0.05).contains(&x) {
        return f32::NAN;
    }
    let a = 1.0 / 5.255;
    -44330.0
        * a
        * x
        * (1.0 + (a - 1.0) * x * 0.5 * (1.0 + (a - 2.0) * x / 3.0 * (1.0 + (a - 3.0) * x * 0.25)))
}
#[test]
fn reset_and_steps() {
    assert_eq!(delta(500, 504), 4);
    assert_eq!(delta(500, 500), 0);
    assert_eq!(delta(500, 1), -1);
    assert_eq!(delta(-1, 1), -1);
}
#[test]
fn compare_reference() {
    let h = height;
    for i in -499..=499 {
        let p = 1000.0 + i as f32 / 10.0;
        let reference = 44330.0 * (1.0 - (p as f64 / 1000.0).powf(1.0 / 5.255));
        assert!((h(1000.0, p) as f64 - reference).abs() < 0.002);
    }
    assert!(h(1000.0, 940.0).is_nan());
    assert!(h(1000.0, f32::NAN).is_nan());
}
