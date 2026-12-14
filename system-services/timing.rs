// History has wall-clock timestamps. Cut all timers at discontinuities instead
// of inventing durations across corrections, date changes or missing records.
use super::{fields, invalid, stamp};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
    time::Instant,
};

include!("timer_core.rs");
#[derive(Default)]
struct Trace {
    ids: BTreeMap<String, usize>,
    events: Vec<[i32; 3]>,
    previous: Option<(u32, u32)>,
}
impl Trace {
    fn line(&mut self, line: &str) -> io::Result<()> {
        let mut parts = line.trim().splitn(4, ' ');
        let Some(now) = stamp(parts.next().unwrap_or(""), parts.next().unwrap_or("")) else {
            return Ok(());
        };
        let level = parts.next().unwrap_or("");
        let marker = level.contains("TIME:") || matches!(level, "START" | "SHUTDOWN" | "OVERFLOW");
        if marker || self.previous.is_some_and(|p| p.0 != now.0 || now.1 < p.1) {
            self.events.push([0, 0, 0]);
        }
        self.previous = Some(now);
        if marker || level.parse::<u8>().is_err() {
            return Ok(());
        }
        let mut malformed = false;
        fields(parts.next().unwrap_or(""), |field| {
            let Some((kind, tag)) = field.split_once('=') else {
                return;
            };
            let key = match kind {
                "+wake_lock" | "-wake_lock" => "global_wake_lock",
                "+state" | "-state" if tag.contains(":\"sensor:") => tag,
                _ => return,
            };
            if !tag.contains(":\"") || !tag.ends_with('"') {
                malformed = true;
                return;
            }
            let id = match self.ids.get(key) {
                Some(id) => *id,
                None => {
                    let id = self.ids.len();
                    self.ids.insert(key.into(), id);
                    id
                }
            };
            self.events.push([
                now.1 as i32,
                id as i32,
                if kind.starts_with('+') { 1 } else { -1 },
            ]);
        })?;
        if malformed {
            return Err(invalid("malformed history tag"));
        }
        Ok(())
    }
    fn replay(&self, timers: &mut [Timer]) {
        replay_events(&self.events, timers);
    }
}

pub fn run(reader: impl BufRead, mode: &str) -> io::Result<()> {
    let mut trace = Trace::default();
    for line in reader.lines() {
        trace.line(&line?)?
    }
    if trace.ids.is_empty() {
        return Err(invalid("no timer events"));
    }
    if mode == "trace" {
        for [time, key, op] in trace.events {
            println!("{time} {key} {op}")
        }
        return Ok(());
    }
    let mut timers = vec![Timer::default(); trace.ids.len()];
    if mode == "bench" {
        // Reuse storage, make results observable and exclude parsing and output.
        for round in 0..31 {
            let start = Instant::now();
            let mut checksum = 0u64;
            for _ in 0..500 {
                trace.replay(&mut timers);
                checksum = checksum.wrapping_add(
                    timers
                        .iter()
                        .map(|t| t.ms + t.completed + t.interrupted + t.unmatched + t.depth)
                        .sum::<u64>(),
                );
            }
            let ns = start.elapsed().as_nanos();
            if round >= 10 {
                eprintln!("{} {checksum}", ns / 500)
            }
        }
    } else {
        trace.replay(&mut timers)
    }
    let mut keys = vec![""; timers.len()];
    for (name, id) in &trace.ids {
        keys[*id] = name;
    }
    println!("id\tms\tcompleted\tinterrupted\tunmatched\topen_depth\tkey");
    for (i, t) in timers.iter().enumerate() {
        println!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}",
            i, t.ms, t.completed, t.interrupted, t.unmatched, t.depth, keys[i]
        )
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run_rows(rows: &[&str]) -> Vec<Timer> {
        let mut trace = Trace::default();
        for row in rows {
            trace.line(row).unwrap()
        }
        let mut timers = vec![Timer::default(); trace.ids.len()];
        trace.replay(&mut timers);
        timers
    }
    #[test]
    fn union_of_nested_intervals() {
        let mut t = Timer::default();
        for (now, op) in [(0, -1), (10, 1), (20, 1), (30, -1), (40, -1), (50, 1)] {
            t.apply(now, op)
        }
        assert_eq!((t.ms, t.completed, t.unmatched, t.depth), (30, 1, 1, 1))
    }
    #[test]
    fn global_lock_different_tags_and_parallel_sensor() {
        let t = run_rows(&[
            r#"12-12 20:00:00.900 060 +wake_lock=1:"one" +state=2:"sensor:0xa""#,
            r#"12-12 20:00:01.100 060 -wake_lock=2:"two""#,
            r#"12-12 20:00:02.000 060 -state=2:"sensor:0xa""#,
        ]);
        assert_eq!((t[0].ms, t[1].ms), (200, 1100))
    }
    #[test]
    fn cuts_on_discontinuities() {
        for cut in [
            "12-13 00:00:00.000 060",
            "12-12 20:00:00.001 060",
            "12-12 20:00:00.110 TIME:",
            "12-12 20:00:00.110 RESET:TIME:",
            "12-12 20:00:00.110 OVERFLOW",
        ] {
            let t = run_rows(&[
                r#"12-12 20:00:00.100 060 +wake_lock=1:"x""#,
                cut,
                r#"12-12 20:00:00.200 060 -wake_lock=1:"x""#,
            ]);
            assert_eq!((t[0].ms, t[0].interrupted, t[0].unmatched), (0, 1, 1))
        }
    }
}
