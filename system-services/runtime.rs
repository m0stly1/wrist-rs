// ART's total is elapsed collector time, not thread CPU. Keep the two
// sources independent, even when they cover the same wall-clock window.
use super::invalid;
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
};

fn scaled(text: &str, units: &[(&str, u64)]) -> Option<u64> {
    let (digits, scale) = units
        .iter()
        .find_map(|&(suffix, scale)| text.strip_suffix(suffix).map(|d| (d, scale)))?;
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    if frac.len() > 9 || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let base = whole.parse::<u64>().ok()?.checked_mul(scale)?;
    if frac.is_empty() {
        return Some(base);
    }
    base.checked_add(frac.parse::<u64>().ok()?.checked_mul(scale)? / 10u64.pow(frac.len() as u32))
}
fn ns(s: &str) -> io::Result<u64> {
    scaled(
        s,
        &[
            ("ns", 1),
            ("us", 1000),
            ("ms", 1_000_000),
            ("s", 1_000_000_000),
        ],
    )
    .ok_or_else(|| invalid("invalid ART duration"))
}
fn bytes(s: &str) -> io::Result<u64> {
    scaled(
        s,
        &[("KB", 1024), ("MB", 1 << 20), ("GB", 1 << 30), ("B", 1)],
    )
    .ok_or_else(|| invalid("invalid ART size"))
}
#[derive(Default, Debug)]
struct Gc {
    cycles: u64,
    elapsed: u64,
    paused: u64,
    longest: u64,
    freed: u64,
}
impl Gc {
    fn add(&mut self, details: &str) -> io::Result<()> {
        let (small, rest) = details
            .split_once(" AllocSpace bytes, ")
            .ok_or_else(|| invalid("missing AllocSpace"))?;
        let large = rest
            .split_once('(')
            .and_then(|(_, s)| s.split_once(") LOS objects"))
            .ok_or_else(|| invalid("missing LOS size"))?
            .0;
        let (pauses, total) = rest
            .split_once(", paused ")
            .and_then(|(_, s)| s.split_once(" total "))
            .ok_or_else(|| invalid("missing ART timings"))?;
        let elapsed = ns(total.trim())?;
        let mut sum = 0u64;
        let mut longest = 0;
        for value in pauses.split(',') {
            let p = ns(value.trim())?;
            sum = sum
                .checked_add(p)
                .ok_or_else(|| invalid("pause overflow"))?;
            longest = longest.max(p);
        }
        let freed = bytes(small)?
            .checked_add(bytes(large)?)
            .ok_or_else(|| invalid("size overflow"))?;
        self.elapsed += elapsed;
        self.paused += sum;
        self.longest = self.longest.max(longest);
        self.cycles += 1;
        self.freed += freed;
        Ok(())
    }
}
pub fn gc(reader: impl BufRead) -> io::Result<()> {
    let mut groups = BTreeMap::<(u32, u32, String), Gc>::new();
    let mut all = Gc::default();
    let mut line = String::new();
    let mut input = reader;
    while input.read_line(&mut line)? > 0 {
        if let Some((head, body)) = line.split_once(" system_server: ") {
            if let Some((reason, details)) = body.split_once(" GC freed ") {
                let mut fields = head.split_whitespace().skip(2);
                let mut id = || {
                    fields
                        .next()
                        .and_then(|v| v.parse::<u32>().ok())
                        .ok_or_else(|| invalid("expected logcat threadtime format"))
                };
                let group = groups.entry((id()?, id()?, reason.to_owned())).or_default();
                let mut event = Gc::default();
                event.add(details)?;
                for dst in [group, &mut all] {
                    dst.cycles += 1;
                    dst.elapsed += event.elapsed;
                    dst.paused += event.paused;
                    dst.longest = dst.longest.max(event.longest);
                    dst.freed += event.freed;
                }
            }
        }
        line.clear();
    }
    if groups.is_empty() {
        return Err(invalid("no system_server GC entries"));
    }
    println!("pid\ttid\treason\tcycles\tapprox_freed_KiB\telapsed_us\tpause_us\tmax_pause_us");
    for ((pid, tid, reason), g) in groups.into_iter().chain([((0, 0, "all".into()), all)]) {
        println!(
            "{pid}\t{tid}\t{reason}\t{}\t{}\t{}\t{}\t{}",
            g.cycles,
            g.freed / 1024,
            g.elapsed / 1000,
            g.paused / 1000,
            g.longest / 1000
        );
    }
    Ok(())
}

#[derive(Default)]
struct Snapshot {
    pid: u32,
    uptime: u64,
    threads: BTreeMap<u32, (String, u64)>,
}
impl Snapshot {
    fn read(mut input: impl BufRead) -> io::Result<Self> {
        let mut line = String::new();
        let mut next = || -> io::Result<String> {
            line.clear();
            if input.read_line(&mut line)? == 0 {
                return Err(invalid("truncated scheduler sample"));
            }
            Ok(line.trim().to_owned())
        };
        let pid = next()?
            .parse()
            .map_err(|_| invalid("missing system_server PID"))?;
        let _wall = next()?
            .parse::<u64>()
            .map_err(|_| invalid("missing wall clock"))?;
        let up = next()?;
        let uptime = scaled(up.split_whitespace().next().unwrap_or(""), &[("", 1000)])
            .ok_or_else(|| invalid("bad uptime"))?;
        let mut snap = Self {
            pid,
            uptime,
            ..Self::default()
        };
        let mut lines = input.lines();
        while let Some(tid) = lines.next() {
            let id = tid?.parse().map_err(|_| invalid("bad thread id"))?;
            let name = lines
                .next()
                .ok_or_else(|| invalid("missing thread name"))??;
            let stat = lines.next().ok_or_else(|| invalid("missing schedstat"))??;
            let cpu = stat
                .split_whitespace()
                .next()
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| invalid("bad schedstat"))?;
            if snap.threads.insert(id, (name, cpu)).is_some() {
                return Err(invalid("duplicate thread"));
            }
        }
        if snap.threads.is_empty() {
            return Err(invalid("empty snapshot"));
        }
        Ok(snap)
    }
    fn delta(&self, b: &Self) -> io::Result<Vec<(u32, &str, u64)>> {
        if self.pid != b.pid || self.uptime >= b.uptime || self.threads.len() != b.threads.len() {
            return Err(invalid("incompatible snapshots"));
        }
        self.threads
            .iter()
            .map(|(&id, (name, cpu))| {
                let (_, end) = b
                    .threads
                    .get(&id)
                    .filter(|(n, _)| n == name)
                    .ok_or_else(|| invalid("thread changed"))?;
                Ok((
                    id,
                    name.as_str(),
                    end.checked_sub(*cpu)
                        .ok_or_else(|| invalid("thread CPU reset"))?,
                ))
            })
            .collect()
    }
}
pub fn cpu(a: impl BufRead, b: impl BufRead) -> io::Result<()> {
    let first = Snapshot::read(a)?;
    let last = Snapshot::read(b)?;
    let rows = first.delta(&last)?;
    println!("tid\tthread\twindow_ms\tthread_cpu_ns");
    for (id, name, cpu) in rows {
        println!("{id}\t{name}\t{}\t{cpu}", last.uptime - first.uptime)
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn separate_pause_from_duration() {
        let mut g = Gc::default();
        g.add("2MB AllocSpace bytes, 2(32KB) LOS objects, 85% free, 44MB/512MB, paused 200us,1.005ms total 1.035s").unwrap();
        assert_eq!(
            (g.cycles, g.freed, g.paused, g.longest, g.elapsed),
            (1, 2080 * 1024, 1205000, 1005000, 1035000000)
        );
        assert!(g.add("invalid").is_err());
        assert_eq!(g.cycles, 1);
    }
    #[test]
    fn cpu_does_not_count_runqueue_wait() {
        let snap = |time: &str, n: &str, cpu: u64| {
            Snapshot::read(format!("896\n11\n{time} 333.9\n908\n{n}\n{cpu} 5000000 3\n").as_bytes())
                .unwrap()
        };
        let a = snap("10.03", "Heap", 10);
        let b = snap("11.04", "Heap", 61);
        assert_eq!(b.uptime - a.uptime, 1010);
        assert_eq!(a.delta(&b).unwrap(), [(908, "Heap", 51)]);
        assert!(a.delta(&snap("10.09", "Other", 61)).is_err());
        assert!(a.delta(&snap("10.09", "Heap", 1)).is_err());
        assert!(b.delta(&a).is_err());
    }
}
