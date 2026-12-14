#[derive(Default, Debug, Clone, Copy, PartialEq)]
struct Timer {
    depth: u64,
    since: u32,
    ms: u64,
    completed: u64,
    interrupted: u64,
    unmatched: u64,
}
impl Timer {
    fn apply(&mut self, now: u32, action: i32) {
        match action {
            1 => {
                if self.depth == 0 {
                    self.since = now
                }
                self.depth += 1;
            }
            -1 if self.depth == 0 => self.unmatched += 1,
            -1 => {
                self.depth -= 1;
                if self.depth == 0 {
                    self.ms += u64::from(now - self.since);
                    self.completed += 1;
                }
            }
            0 => {
                self.interrupted += u64::from(self.depth != 0);
                self.depth = 0;
            }
            _ => unreachable!(),
        }
    }
}

fn replay_events(events: &[[i32; 3]], timers: &mut [Timer]) {
    timers.fill(Timer::default());
    for &[t, id, action] in events {
        if action == 0 {
            for timer in timers.iter_mut() {
                timer.apply(0, 0)
            }
        } else {
            timers[id as usize].apply(t as u32, action)
        }
    }
}
