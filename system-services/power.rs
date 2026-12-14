// Partial wake locks, after permission and policy checks. A token represents
// one Binder lock, not the client's local reference count.
use super::{fields, invalid, stamp};
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub plugged: Option<bool>,
    pub screen: Option<bool>,
}
impl State {
    fn bucket(self) -> usize {
        match (self.plugged, self.screen) {
            (Some(true), _) => 0,
            (Some(false), Some(true)) => 1,
            (Some(false), Some(false)) => 2,
            _ => 3,
        }
    }
}

#[derive(Default, Debug)]
pub struct Stats {
    pub millis: [u64; 4],
    pub completed: u64,
    pub cut: u64,
    pending: [u64; 4],
    count: usize,
    since: u64,
}
impl Stats {
    fn flush(&mut self, now: u64, state: State) {
        if self.count > 0 {
            self.pending[state.bucket()] += now - self.since;
        }
        self.since = now;
    }
    fn start(&mut self, now: u64) {
        if self.count == 0 {
            self.since = now
        }
        self.count += 1
    }
    fn stop(&mut self, now: u64, state: State) {
        self.flush(now, state);
        self.count -= 1;
        if self.count == 0 {
            for (dst, src) in self.millis.iter_mut().zip(self.pending) {
                *dst += src
            }
            self.pending = [0; 4];
            self.completed += 1;
        }
    }
    fn interrupt(&mut self) {
        self.cut += u64::from(self.count > 0);
        self.pending = [0; 4];
        self.count = 0;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Change {
    BlockSuspend,
    AllowSuspend,
    Unchanged,
    UnknownToken,
}

#[derive(Default)]
pub struct Locks {
    tokens: BTreeMap<u64, u32>,
    disabled: BTreeMap<u64, u32>,
    pub owners: BTreeMap<u32, Stats>,
    pub total: Stats,
    state: State,
    last: u64,
}
impl Locks {
    fn advance(&mut self, now: u64) -> Result<(), &'static str> {
        if now < self.last {
            return Err("non-monotonic event");
        }
        self.last = now;
        Ok(())
    }
    pub fn acquire(&mut self, now: u64, token: u64, uid: u32) -> Result<Change, &'static str> {
        self.advance(now)?;
        if let Some(old) = self.disabled.get_mut(&token) {
            *old = uid;
            return Ok(Change::Unchanged);
        }
        let first = self.tokens.is_empty();
        match self.tokens.insert(token, uid) {
            Some(old) if old == uid => return Ok(Change::Unchanged),
            Some(old) => self.owners.get_mut(&old).unwrap().stop(now, self.state),
            None => self.total.start(now),
        }
        self.owners.entry(uid).or_default().start(now);
        Ok(if first {
            Change::BlockSuspend
        } else {
            Change::Unchanged
        })
    }
    // Retain ownership while policy excludes the lock from suspend decisions.
    pub fn set_enabled(
        &mut self,
        now: u64,
        token: u64,
        enabled: bool,
    ) -> Result<Change, &'static str> {
        self.advance(now)?;
        if enabled {
            if let Some(uid) = self.disabled.remove(&token) {
                return self.acquire(now, token, uid);
            }
        } else if let Some(&uid) = self.tokens.get(&token) {
            let change = self.release(now, token)?;
            self.disabled.insert(token, uid);
            return Ok(change);
        }
        Ok(
            if self.tokens.contains_key(&token) || self.disabled.contains_key(&token) {
                Change::Unchanged
            } else {
                Change::UnknownToken
            },
        )
    }
    // Binder death and explicit release remove the same token.
    pub fn release(&mut self, now: u64, token: u64) -> Result<Change, &'static str> {
        self.advance(now)?;
        if self.disabled.remove(&token).is_some() {
            return Ok(Change::Unchanged);
        }
        let Some(uid) = self.tokens.remove(&token) else {
            return Ok(Change::UnknownToken);
        };
        self.owners.get_mut(&uid).unwrap().stop(now, self.state);
        self.total.stop(now, self.state);
        Ok(if self.tokens.is_empty() {
            Change::AllowSuspend
        } else {
            Change::Unchanged
        })
    }
    pub fn set_state(&mut self, now: u64, next: State) -> Result<(), &'static str> {
        self.advance(now)?;
        if next != self.state {
            self.total.flush(now, self.state);
            for s in self.owners.values_mut().filter(|s| s.count > 0) {
                s.flush(now, self.state)
            }
            self.state = next;
        }
        Ok(())
    }
    fn cut(&mut self) {
        self.tokens.clear();
        self.disabled.clear();
        self.last = 0;
        self.total.interrupt();
        for s in self.owners.values_mut() {
            s.interrupt()
        }
    }
}

// History supplies a global flag, not actual tokens or owners. Only report
// the union. An acquire and the corresponding release may have different tags.
#[derive(Default)]
struct History {
    locks: Locks,
    previous: Option<(u32, u32)>,
    unmatched: u64,
    repeated: u64,
}
impl History {
    fn line(&mut self, line: &str) -> io::Result<()> {
        let mut parts = line.trim().splitn(4, ' ');
        let Some(now) = stamp(parts.next().unwrap_or(""), parts.next().unwrap_or("")) else {
            return Ok(());
        };
        let level = parts.next().unwrap_or("");
        let marker = level.contains("TIME:") || matches!(level, "START" | "SHUTDOWN" | "OVERFLOW");
        if marker || self.previous.is_some_and(|p| p.0 != now.0 || now.1 < p.1) {
            self.locks.cut();
            if marker && level != "TIME:" {
                self.locks.state = State::default()
            }
        }
        self.previous = Some(now);
        if marker || level.parse::<u8>().is_err() {
            return Ok(());
        }
        let mut state = self.locks.state;
        let mut actions = Vec::new();
        fields(parts.next().unwrap_or(""), |f| match f {
            "+screen" => state.screen = Some(true),
            "-screen" => state.screen = Some(false),
            "+plugged" => state.plugged = Some(true),
            "-plugged" | "plug=none" => state.plugged = Some(false),
            f if f.starts_with("plug=") => state.plugged = Some(true),
            f if f.starts_with("+wake_lock=") => actions.push(true),
            f if f.starts_with("-wake_lock=") => actions.push(false),
            _ => {}
        })?;
        let t = u64::from(now.1);
        self.locks.set_state(t, state).map_err(invalid)?;
        for start in actions {
            if start {
                if self.locks.acquire(t, 0, 0).map_err(invalid)? == Change::Unchanged {
                    self.repeated += 1
                }
            } else if self.locks.release(t, 0).map_err(invalid)? == Change::UnknownToken {
                self.unmatched += 1
            }
        }
        Ok(())
    }
}
pub fn run(mut reader: impl BufRead) -> io::Result<()> {
    let mut h = History::default();
    let mut line = String::new();
    while reader.read_line(&mut line)? > 0 {
        h.line(&line)?;
        line.clear()
    }
    let s = &h.locks.total;
    if s.completed == 0 {
        return Err(invalid("no complete global lock intervals"));
    }
    println!("plugged_ms\tbattery_screen_on_ms\tbattery_screen_off_ms\tunknown_ms\tcompleted\tcut\tunmatched\trepeated\topen");
    let [p, on, off, u] = s.millis;
    println!(
        "{p}\t{on}\t{off}\t{u}\t{}\t{}\t{}\t{}\t{}",
        s.completed, s.cut, h.unmatched, h.repeated, s.count
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_first_and_last_token_signal() {
        let mut l = Locks::default();
        assert_eq!(l.acquire(10, 1, 7), Ok(Change::BlockSuspend));
        assert_eq!(l.acquire(12, 1, 7), Ok(Change::Unchanged));
        assert_eq!(l.acquire(15, 2, 7), Ok(Change::Unchanged));
        assert_eq!(l.release(20, 1), Ok(Change::Unchanged));
        assert_eq!(l.release(21, 1), Ok(Change::UnknownToken));
        assert_eq!(l.release(30, 2), Ok(Change::AllowSuspend));
        assert_eq!(l.owners[&7].millis[3], 20);
        assert_eq!(l.total.completed, 1)
    }
    #[test]
    fn transfer_and_overlap() {
        let mut l = Locks::default();
        l.acquire(0, 1, 7).unwrap();
        l.acquire(2, 2, 8).unwrap();
        l.acquire(6, 1, 8).unwrap();
        l.release(7, 2).unwrap();
        l.release(10, 1).unwrap();
        assert_eq!(l.total.millis[3], 10);
        assert_eq!(l.owners[&7].millis[3], 6);
        assert_eq!(l.owners[&8].millis[3], 8)
    }
    #[test]
    fn backwards_rejected_without_mutating_lock() {
        let mut l = Locks::default();
        l.acquire(8, 1, 7).unwrap();
        assert!(l.release(7, 1).is_err());
        assert_eq!(l.release(9, 1), Ok(Change::AllowSuspend))
    }
    #[test]
    fn screen_and_plug_split_global_intervals() {
        let mut h = History::default();
        for (i, s) in [
            "plug=none +screen +wake_lock=1:\"x\"",
            "-screen",
            "+plugged",
            "-wake_lock=2:\"y\"",
        ]
        .iter()
        .enumerate()
        {
            h.line(&format!("12-14 08:00:0{i}.000 050 {s}")).unwrap()
        }
        assert_eq!(h.locks.total.millis, [1000, 1000, 1000, 0])
    }
    #[test]
    fn cut_discards_pending_even_after_a_change() {
        let mut h = History::default();
        for (i, s) in [
            "050 +wake_lock=1:\"x\"",
            "050 +screen",
            "TIME:",
            "050 -wake_lock=2:\"y\"",
        ]
        .iter()
        .enumerate()
        {
            h.line(&format!("12-14 08:00:0{i}.000 {s}")).unwrap()
        }
        assert_eq!(h.locks.total.millis, [0; 4]);
        assert_eq!((h.locks.total.cut, h.unmatched), (1, 1))
    }
}

#[test]
fn disabled_transfer_and_release() {
    let mut l = Locks::default();
    l.acquire(0, 1, 7).unwrap();
    assert_eq!(l.set_enabled(2, 1, false), Ok(Change::AllowSuspend));
    assert_eq!(l.acquire(4, 1, 8), Ok(Change::Unchanged));
    assert_eq!(l.set_enabled(7, 1, true), Ok(Change::BlockSuspend));
    assert_eq!(l.set_enabled(8, 1, true), Ok(Change::Unchanged));
    l.set_enabled(10, 1, false).unwrap();
    assert_eq!(l.release(20, 1), Ok(Change::Unchanged));
    assert_eq!(l.set_enabled(21, 1, true), Ok(Change::UnknownToken));
    assert_eq!(
        (
            l.total.millis[3],
            l.owners[&7].millis[3],
            l.owners[&8].millis[3]
        ),
        (5, 2, 3)
    );
}
