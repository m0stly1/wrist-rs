// Samsung dumpsys power records completed holds as REL plus a duration.
// Synthetic token IDs distinguish simultaneous releases of the same tag.
use super::{invalid, power::Locks, stamp};
use std::collections::BTreeMap;
use std::io::{self, BufRead};

fn duration(text: &str) -> Option<u64> {
    if text == "0" {
        return Some(0);
    }
    let mut rest = text.strip_prefix('+')?;
    let mut total = 0u64;
    let mut last = u64::MAX;
    while !rest.is_empty() {
        let i = rest.find(|c: char| !c.is_ascii_digit())?;
        let n = rest[..i].parse::<u64>().ok()?;
        let (unit, factor) = [
            ("ms", 1),
            ("s", 1000),
            ("m", 60000),
            ("h", 3600000),
            ("d", 86400000),
        ]
        .into_iter()
        .find(|(u, _)| rest[i..].starts_with(u))?;
        if factor >= last {
            return None;
        }
        total = total.checked_add(n.checked_mul(factor)?)?;
        rest = &rest[i + unit.len()..];
        last = factor;
    }
    (last != u64::MAX).then_some(total)
}

#[derive(Default)]
struct Report {
    holds: BTreeMap<u32, (u64, u64)>,
    edges: Vec<(u64, bool, u64, u32)>,
    day: Option<u32>,
    rows: u64,
}
impl Report {
    fn line(&mut self, line: &str) -> io::Result<()> {
        if !line.contains(" - REL ") || !line.trim_end().ends_with("(partial)") {
            return Ok(());
        }
        let mut f = line.split_whitespace();
        let (day, t) = stamp(f.next().unwrap_or(""), f.next().unwrap_or(""))
            .ok_or_else(|| invalid("invalid release time"))?;
        if self.day.replace(day).is_some_and(|prev| prev != day) {
            return Err(invalid("select a single date for partial replay"));
        }
        let ms = f
            .next()
            .and_then(duration)
            .ok_or_else(|| invalid("invalid release duration"))?;
        if f.next() != Some("-") {
            return Err(invalid("invalid release record"));
        }
        let uid = f
            .next()
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| invalid("invalid release UID"))?;
        let end = u64::from(t);
        let start = end
            .checked_sub(ms)
            .ok_or_else(|| invalid("hold crosses midnight"))?;
        self.rows += 1;
        let entry = self.holds.entry(uid).or_default();
        entry.0 += 1;
        entry.1 += ms;
        if ms > 0 {
            self.edges.push((start, true, self.rows, uid));
            self.edges.push((end, false, self.rows, uid));
        }
        Ok(())
    }
    // Split each time slice equally among distinct active UIDs. Assign
    // sub-nanosecond rounding remainders deterministically in UID order.
    fn replay(&mut self) -> (Locks, BTreeMap<u32, u64>) {
        self.edges.sort_unstable();
        let mut locks = Locks::default();
        let mut active = BTreeMap::<u32, usize>::new();
        let mut shares = BTreeMap::<u32, u64>::new();
        let mut prev = 0;
        for &(t, start, token, uid) in &self.edges {
            if t > prev && !active.is_empty() {
                let ns = (t - prev) * 1_000_000;
                let n = active.len() as u64;
                for (i, &owner) in active.keys().enumerate() {
                    *shares.entry(owner).or_default() += ns / n + u64::from((i as u64) < ns % n);
                }
            }
            if start {
                locks.acquire(t, token, uid).unwrap();
                *active.entry(uid).or_default() += 1;
            } else {
                locks.release(t, token).unwrap();
                let count = active.get_mut(&uid).unwrap();
                *count -= 1;
                if *count == 0 {
                    active.remove(&uid);
                }
            }
            prev = t;
        }
        (locks, shares)
    }
}
pub fn run(reader: impl BufRead) -> io::Result<()> {
    let mut r = Report::default();
    for line in reader.lines() {
        r.line(&line?)?
    }
    if r.rows == 0 {
        return Err(invalid("no Samsung partial lock releases"));
    }
    let (locks, shares) = r.replay();
    println!("uid\treleases\traw_ms\tunion_ms\tshared_ns");
    for (uid, (count, raw)) in &r.holds {
        let union = locks.owners.get(uid).map_or(0, |s| s.millis[3]);
        let share = shares.get(uid).copied().unwrap_or(0);
        println!("{uid}\t{count}\t{raw}\t{union}\t{share}");
    }
    eprintln!(
        "releases={} global_union_ms={}",
        r.rows, locks.total.millis[3]
    );
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn same_tag_overlap_and_distinct_uid_share() {
        let mut r = Report::default();
        for (uid, t, len) in [(1, 10, 10), (1, 8, 6), (2, 15, 10), (3, 3, 0)] {
            r.line(&format!(
                "12-14 08:00:00.{t:03} +{len}ms - {uid} (app) - REL same (partial)"
            ))
            .unwrap();
        }
        let (l, s) = r.replay();
        assert_eq!(l.total.millis[3], 15);
        assert_eq!(l.owners[&1].millis[3], 10);
        assert_eq!(r.holds[&1], (2, 16));
        assert_eq!((s[&1], s[&2]), (7500000, 7500000));
        assert_eq!(r.holds[&3], (1, 0));
    }
    #[test]
    fn duration_units_and_invalid_rows() {
        assert_eq!(duration("+1m54s389ms"), Some(114389));
        for v in ["+", "-3ms", "+3ms1s", "+2ms4ms", "+8"] {
            assert_eq!(duration(v), None)
        }
        let mut r = Report::default();
        assert!(r
            .line("12-14 00:00:00.001 +8ms - 1 (a) - REL x (partial)")
            .is_err());
    }
    #[test]
    fn rounding_is_conservative() {
        let mut r = Report::default();
        for uid in 1..=3 {
            r.line(&format!(
                "12-14 08:00:00.001 +1ms - {uid} (a) - REL x (partial)"
            ))
            .unwrap();
        }
        let (l, s) = r.replay();
        assert_eq!(s.values().sum::<u64>(), l.total.millis[3] * 1_000_000);
    }
}
