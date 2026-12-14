// One generated, label-free trace per build. No JNI pointers are dereferenced.
#![no_std]
include!("timer_core.rs");
include!(env!("WRIST_TRACE"));

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { core::arch::asm!("udf #0", options(noreturn)) }
}

#[no_mangle]
pub extern "system" fn Java_WatchBench_replay(_: usize, _: usize, field: i32) -> i64 {
    let mut timers = [Timer::default(); COUNT];
    replay_events(core::hint::black_box(EVENTS), &mut timers);
    if field < 0 {
        return timers
            .iter()
            .map(|t| t.ms + t.completed + t.interrupted + t.unmatched + t.depth)
            .sum::<u64>() as i64;
    }
    let Some(t) = timers.get(field as usize / 5) else {
        return -1;
    };
    [t.ms, t.completed, t.interrupted, t.unmatched, t.depth][field as usize % 5] as i64
}
