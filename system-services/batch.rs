// One bounded queue per subscriber. The host schedules deadline() even if
// no new sample arrives. The replay adapter advances a virtual clock.
use super::invalid;
use std::io::{self, BufRead};

pub struct Batch<T> {
    data: Vec<T>,
    capacity: usize,
    latency_ns: u64,
    deadline: Option<u64>,
    last: u64,
}
impl<T> Batch<T> {
    pub fn new(capacity: usize, latency_ns: u64) -> Result<Self, &'static str> {
        if capacity == 0 {
            return Err("empty sensor buffer");
        }
        Ok(Self {
            data: Vec::with_capacity(capacity),
            capacity,
            latency_ns,
            deadline: None,
            last: 0,
        })
    }
    pub fn deadline(&self) -> Option<u64> {
        self.deadline
    }
    pub fn flush(&mut self, send: &mut impl FnMut(&[T])) {
        if !self.data.is_empty() {
            send(&self.data);
            self.data.clear();
        }
        self.deadline = None;
    }
    pub fn advance(&mut self, now: u64, send: &mut impl FnMut(&[T])) -> Result<(), &'static str> {
        if now < self.last {
            return Err("out-of-order sensor event");
        }
        self.last = now;
        if self.deadline.is_some_and(|time| time <= now) {
            self.flush(send)
        }
        Ok(())
    }
    pub fn push(
        &mut self,
        now: u64,
        sample: T,
        send: &mut impl FnMut(&[T]),
    ) -> Result<(), &'static str> {
        self.advance(now, send)?;
        if self.data.is_empty() {
            self.deadline = Some(now.saturating_add(self.latency_ns))
        }
        self.data.push(sample);
        if self.data.len() == self.capacity || self.latency_ns == 0 {
            self.flush(send)
        }
        Ok(())
    }
}

fn replay(times: &[u64], cap: usize, ms: u64) -> io::Result<usize> {
    let mut q = Batch::new(cap, ms * 1_000_000).map_err(invalid)?;
    let mut sent = 0;
    let mut count = 0;
    let mut send = |data: &[u64]| {
        assert_eq!(data, &times[sent..sent + data.len()]);
        sent += data.len();
        count += 1;
    };
    for &t in times {
        if let Some(deadline) = q.deadline().filter(|&d| d <= t) {
            q.advance(deadline, &mut send).map_err(invalid)?;
        }
        q.push(t, t, &mut send).map_err(invalid)?;
    }
    q.flush(&mut send);
    assert_eq!(sent, times.len());
    Ok(count)
}

pub fn run(reader: impl BufRead) -> io::Result<()> {
    let mut remaining = 0;
    let mut name = String::new();
    let mut times = Vec::new();
    let mut seen = 0;
    println!("sensor\tsamples\tcapacity\tlatency_ms\tbatches");
    for line in reader.lines() {
        let line = line?;
        if remaining == 0 {
            if let Some((sensor, count)) = line.split_once(": last ") {
                if !matches!(
                    sensor.trim(),
                    "LSM6DSV Accelerometer" | "Samsung Step Counter"
                ) {
                    continue;
                }
                remaining = count
                    .strip_suffix(" events")
                    .and_then(|n| n.parse::<usize>().ok())
                    .ok_or_else(|| invalid("invalid sample count"))?;
                name = sensor.trim().to_owned();
                times.clear();
            }
            continue;
        }
        let ts = line
            .split_once("(ts=")
            .and_then(|(_, v)| v.split_once(','))
            .map(|(t, _)| t)
            .ok_or_else(|| invalid("missing sensor timestamp"))?;
        let (s, f) = ts
            .split_once('.')
            .ok_or_else(|| invalid("invalid timestamp"))?;
        if f.len() != 9 || !f.bytes().all(|v| v.is_ascii_digit()) {
            return Err(invalid("expected nanoseconds"));
        }
        let ns = s
            .parse::<u64>()
            .ok()
            .and_then(|s| s.checked_mul(1_000_000_000))
            .and_then(|n| n.checked_add(f.parse().ok()?))
            .ok_or_else(|| invalid("invalid nanoseconds"))?;
        times.push(ns);
        remaining -= 1;
        if remaining == 0 {
            for (cap, ms) in [(1, 0), (8, 100), (32, 1000)] {
                println!(
                    "{name}\t{}\t{cap}\t{ms}\t{}",
                    times.len(),
                    replay(&times, cap, ms)?
                );
            }
            seen += 1;
        }
    }
    if remaining != 0 || seen == 0 {
        return Err(invalid("missing or incomplete sensor history"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_ordered() {
        let times = [1, 1, 2, 3, 4, 5, 6];
        assert_eq!(replay(&times, 3, 1).unwrap(), 3);
        assert_eq!(replay(&times, 3, 0).unwrap(), 7);
        assert!(replay(&[3, 1], 2, 10).is_err());
        assert!(Batch::<u64>::new(0, 100).is_err());
    }
    #[test]
    fn independent_deadlines_and_idle_flush() {
        let mut a = Batch::new(4, 5).unwrap();
        let mut b = Batch::new(4, 9).unwrap();
        let mut delivered = vec![];
        let mut send = |d: &[i32]| delivered.push(d.to_vec());
        a.push(2, 1, &mut send).unwrap();
        b.push(2, 2, &mut send).unwrap();
        a.push(5, 3, &mut send).unwrap();
        assert_eq!(a.deadline(), Some(7));
        a.advance(7, &mut send).unwrap();
        b.advance(7, &mut send).unwrap();
        assert_eq!(b.deadline(), Some(11));
        b.advance(11, &mut send).unwrap();
        b.flush(&mut send);
        assert_eq!(delivered, [vec![1, 3], vec![2]]);
    }
    #[test]
    fn exact_boundary_starts_new_batch() {
        assert_eq!(replay(&[0, 1_000_000, 1_000_001], 4, 1).unwrap(), 2);
    }
}
