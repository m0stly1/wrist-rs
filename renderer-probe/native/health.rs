// Inputs are wall-clock milliseconds. Use each sample's own time-zone offset
// to distinguish days on DST transitions. No per-batch Calendar is needed.
const PULSE_CHANGED: i32 = 1;
const STEPS_CHANGED: i32 = 2;
fn same_day(stamp: i64, offset: i32, midnight: i64) -> bool {
    (0..86_400_000).contains(&stamp.saturating_add(offset as i64).saturating_sub(midnight))
}

#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_HeartRateService_changes(
    _: usize,
    _: usize,
    now: i64,
    local_minute: i32,
    old_pulse: i64,
    pulse: i64,
    bpm: i32,
    old_step_time: i64,
    step_time: i64,
    old_steps: i32,
    steps: i32,
    old_offset: i32,
    offset: i32,
) -> i32 {
    let newer = |old: i64, stamp: i64| stamp > 0 && stamp <= now && (old > now || stamp > old);
    let mut flags = 0;
    if (1..=300).contains(&bpm) && newer(old_pulse, pulse) {
        flags |= PULSE_CHANGED;
    }
    if steps >= 0 && newer(old_step_time, step_time) {
        let midnight = local_minute.div_euclid(1440) as i64 * 86_400_000;
        if same_day(step_time, offset, midnight)
            && (old_steps != steps
                || old_step_time <= 0
                || old_step_time > now
                || !same_day(old_step_time, old_offset, midnight))
        {
            flags |= STEPS_CHANGED;
        }
    }
    flags
}

// Health Services throttles flush requests. A valid cached reading is
// sufficient during ordinary engine recreation, even when it is old.
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_HeartRateService_needsInitialData(
    _: usize,
    _: usize,
    now: i64,
    measured: i64,
    bpm: i32,
) -> u8 {
    (measured <= 0 || measured > now || !(1..=300).contains(&bpm)) as u8
}

#[cfg(test)]
mod health_tests {
    use super::*;
    #[test]
    fn filter_replayed_health_samples() {
        let changes = Java_dev_watch8_surface_HeartRateService_changes;
        let f = |old_pulse, pulse, bpm, old_step, step, old_count, count| {
            changes(
                0, 0, 500, 0, old_pulse, pulse, bpm, old_step, step, old_count, count, 0, 0,
            )
        };
        assert_eq!(f(300, 400, 75, 300, 400, 20, 20), 1);
        assert_eq!(f(300, 300, 75, 300, 300, 20, 20), 0);
        assert_eq!(f(300, 501, 75, 300, 400, 20, 21), 2);
        assert_eq!(f(300, 400, 301, 100, 99, 20, 21), 0);
        assert_eq!(f(600, 400, 75, 600, 400, 20, 20), 3);
        assert_eq!(f(0, 0, 0, 0, 400, -1, 0), 2);
    }
    #[test]
    fn midnight_reset_and_dst() {
        let hour = 3600000;
        let today = 86400000i64 * 20000;
        let f = |old, step, off1, off2| {
            Java_dev_watch8_surface_HeartRateService_changes(
                0,
                0,
                today + 7200000,
                20000 * 1440 + 240,
                0,
                0,
                0,
                old,
                step,
                0,
                0,
                off1,
                off2,
            )
        };
        assert_eq!(
            f(today - 3600001, today - 3600000, hour, hour),
            STEPS_CHANGED
        );
        assert_eq!(f(today - 7200000, today - 3600001, hour, hour), 0);
        assert_eq!(f(today - 3600000, today + 60000, hour, 2 * hour), 0);
        assert_eq!(f(today - 7200000, today + 60000, 2 * hour, hour), 0);
    }
    #[test]
    fn restart_with_cache_does_not_flush() {
        let needs = Java_dev_watch8_surface_HeartRateService_needsInitialData;
        assert_eq!(needs(0, 0, 100, 0, 0), 1);
        assert_eq!(needs(0, 0, 100, 101, 70), 1);
        assert_eq!(needs(0, 0, 100, 10, 70), 0);
        assert_eq!(needs(0, 0, 100, 10, 0), 1);
    }
}

// A restored cache can predate today's first passive batch.
#[no_mangle]
pub extern "system" fn Java_dev_watch8_surface_StepCard_today(
    _: usize,
    _: usize,
    now: i64,
    local_minute: i32,
    stamp: i64,
    offset: i32,
    count: i32,
) -> i32 {
    let midnight = local_minute.div_euclid(1440) as i64 * 86_400_000;
    if count >= 0 && stamp > 0 && stamp <= now && same_day(stamp, offset, midnight) {
        count
    } else {
        -1
    }
}

#[test]
fn restored_step_card_only_shows_current_local_day() {
    let day = 86_400_000i64 * 20_500;
    let hour = 3_600_000;
    let count = |t, offset, n| {
        Java_dev_watch8_surface_StepCard_today(0, 0, day + hour, 20500 * 1440 + 180, t, offset, n)
    };
    assert_eq!(count(day - 3_600_001, 3_600_000, 2300), -1);
    assert_eq!(count(day - 3_600_000, 3_600_000, 0), 0);
    assert_eq!(count(day, 3_600_000, 1500), 1500);
    assert_eq!(count(day + hour + 1, 7_200_000, 55), -1);
    assert_eq!(count(0, 0, 5), -1);
    assert_eq!(count(day, 3_600_000, -1), -1);
}
