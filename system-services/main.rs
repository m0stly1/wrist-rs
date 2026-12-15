// Offline adapter for Samsung Battery History format 2 and Android LooperStats.
mod awl;
pub mod batch;
pub mod bindings;
mod counters;
mod partial;
pub mod power;
mod runtime;
mod timing;
use counters::Counter;
use std::{
    collections::BTreeMap,
    env,
    fs::File,
    io::{self, BufRead, BufReader},
};

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

// Split at spaces outside quoted tags. A tag may contain what looks like another event.
fn fields(mut s: &str, mut emit: impl FnMut(&str)) -> io::Result<()> {
    while !s.is_empty() {
        let mut quoted = false;
        let mut escape = false;
        let mut end = s.len();
        for (i, b) in s.bytes().enumerate() {
            if escape {
                escape = false;
                continue;
            }
            match b {
                b'\\' if quoted => escape = true,
                b'"' => quoted = !quoted,
                b' ' if !quoted => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        if quoted {
            return Err(invalid("unterminated quoted tag"));
        }
        emit(&s[..end]);
        s = s[end..].trim_start();
    }
    Ok(())
}

#[derive(Default)]
struct History {
    rows: BTreeMap<&'static str, BTreeMap<String, Counter>>,
    screen: Option<(u32, u32)>,
    screen_count: u64,
    rejected: u64,
    wifi: Option<bool>,
    // Indexed by unknown, off, on. A reason can include more than one IRQ.
    wlan: [u64; 3],
}
fn stamp(date: &str, time: &str) -> Option<(u32, u32)> {
    let (month, day) = date.split_once('-')?;
    let (h, rest) = time.split_once(':')?;
    let (m, rest) = rest.split_once(':')?;
    let (s, ms) = rest.split_once('.')?;
    if ms.len() != 3 {
        return None;
    }
    let [month, day, h, m, s, ms] = [month, day, h, m, s, ms].map(|v| v.parse::<u32>().ok());
    let (month, day, h, m, s, ms) = (month?, day?, h?, m?, s?, ms?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || h >= 24
        || m >= 60
        || s >= 60
        || ms >= 1000
    {
        return None;
    }
    Some((month * 100 + day, ((h * 60 + m) * 60 + s) * 1000 + ms))
}
impl History {
    fn line(&mut self, line: &str) -> io::Result<()> {
        let mut parts = line.trim().splitn(4, ' ');
        let Some(now) = stamp(parts.next().unwrap_or(""), parts.next().unwrap_or("")) else {
            return Ok(());
        };
        let level = parts.next().unwrap_or("");
        if level.contains("TIME:") || matches!(level, "START" | "SHUTDOWN" | "OVERFLOW") {
            self.screen = None;
            if level != "TIME:" {
                self.wifi = None;
                for c in self.rows.values_mut().flat_map(|group| group.values_mut()) {
                    c.open = 0;
                }
            }
            return Ok(());
        }
        if level.parse::<u8>().is_err() {
            return Ok(());
        }
        let body = parts.next().unwrap_or("");
        fields(body, |field| {
            if matches!(field, "+wifi" | "-wifi") {
                self.wifi = Some(field == "+wifi");
                return;
            }
            if field == "+screen" {
                self.screen = Some(now);
                self.screen_count += 1;
                return;
            }
            if field == "-screen" {
                self.screen = None;
                return;
            }
            let Some((kind, tag)) = field.split_once('=') else {
                return;
            };
            let class = match kind {
                "+wake_lock" | "-wake_lock" => "lock",
                "+state" | "-state" if tag.contains(":\"sensor:") => "sensor",
                "wake_reason" if tag.contains(":\"Abort:") => "abort",
                "wake_reason" => "reason",
                _ => return,
            };
            if !tag.ends_with('"') || !tag.contains(":\"") {
                self.rejected += 1;
                return;
            }
            if class == "reason" && tag.contains("wlan_mbox_irq") {
                self.wlan[match self.wifi {
                    None => 0,
                    Some(false) => 1,
                    Some(true) => 2,
                }] += 1;
            }
            let near = self.screen.is_some_and(|(day, t)| {
                day == now.0 && now.1.checked_sub(t).is_some_and(|v| v <= 250)
            });
            // Borrow the tag on hits. Copy it only once per distinct key.
            let group = self.rows.entry(class).or_default();
            if !group.contains_key(tag) {
                group.insert(tag.into(), Counter::default());
            }
            let c = group.get_mut(tag).unwrap();
            if matches!(class, "abort" | "reason") {
                c.starts += 1
            } else if class == "lock" {
                // Global history transitions may carry different start and end tags.
                if kind.starts_with('+') {
                    c.starts += 1
                } else {
                    c.stops += 1
                }
            } else {
                c.record(kind.starts_with('+'), near)
            }
        })
    }
    fn report(&self) -> io::Result<()> {
        if self.rows.is_empty() || self.rejected > 0 {
            return Err(invalid("missing events or invalid tags"));
        }
        let [unknown, off, on] = self.wlan;
        eprintln!("wlan_mbox_irq wifi_unknown={unknown} wifi_off={off} wifi_on={on}");
        println!("screen_on\t{}", self.screen_count);
        println!("kind\tkey\tstarts_or_hits\tstops\topen\tunmatched_stops\tstarts_within_250ms_after_screen_on");
        for (class, group) in &self.rows {
            for (key, c) in group {
                let key = key.replace('\t', " ");
                print!("{class}\t{key}\t{}\t{}", c.starts, c.stops);
                if *class == "sensor" {
                    println!("\t{}\t{}\t{}", c.open, c.unmatched, c.near_screen)
                } else {
                    println!("\t-\t-\t-")
                }
            }
        }
        Ok(())
    }
}

type MessageKey = (String, String, String, String);
#[derive(Default)]
struct Looper(BTreeMap<MessageKey, [u64; 3]>);
impl Looper {
    fn line(&mut self, line: &str) -> io::Result<()> {
        let mut f = line.split(',');
        let (Some(uid), Some(thread), Some(handler), Some(message)) =
            (f.next(), f.next(), f.next(), f.next())
        else {
            return Ok(());
        };
        if !matches!(
            thread,
            "PowerManagerService"
                | "batterystats-handler"
                | "android.display"
                | "android.anim"
                | "android.anim.lf"
        ) {
            return Ok(());
        }
        let mut number = |skip| {
            f.nth(skip)
                .and_then(|v| v.parse::<u64>().ok())
                .ok_or_else(|| invalid("invalid LooperStats row"))
        };
        let values = [number(1)?, number(0)?, number(2)?];
        let counts = self
            .0
            .entry((thread.into(), uid.into(), handler.into(), message.into()))
            .or_default();
        for (count, v) in counts.iter_mut().zip(values) {
            *count += v
        }
        Ok(())
    }
    fn report(&self) -> io::Result<()> {
        if self.0.is_empty() {
            return Err(invalid("no supported LooperStats rows"));
        }
        println!("thread\twork_source\tmessage\tcount\tsamples\tsampled_cpu_us\thandler");
        for ((thread, uid, handler, msg), [count, n, cpu]) in &self.0 {
            println!("{thread}\t{uid}\t{msg}\t{count}\t{n}\t{cpu}\t{handler}");
        }
        Ok(())
    }
}
fn main() -> io::Result<()> {
    let args: Vec<_> = env::args().collect();
    if args.len() == 4 && args[1] == "awl" {
        return awl::run(
            BufReader::new(File::open(&args[2])?),
            BufReader::new(File::open(&args[3])?),
        );
    }
    if args.len() == 4 && args[1] == "cpu" {
        return runtime::cpu(
            BufReader::new(File::open(&args[2])?),
            BufReader::new(File::open(&args[3])?),
        );
    }
    if args.len() != 3
        || !matches!(
            args[1].as_str(),
            "gc" | "bindings"
                | "batch"
                | "partial"
                | "power"
                | "history"
                | "looper"
                | "timers"
                | "trace"
                | "bench"
        )
    {
        return Err(invalid(
            "usage: wrist-stats awl|cpu BEFORE AFTER or wrist-stats gc|bindings|batch|partial|power|history|looper|timers|trace|bench FILE",
        ));
    }
    let mut input = BufReader::new(File::open(&args[2])?);
    if args[1] == "gc" {
        return runtime::gc(input);
    }
    if args[1] == "bindings" {
        return bindings::run(input);
    }
    if args[1] == "batch" {
        return batch::run(input);
    }
    if args[1] == "partial" {
        return partial::run(input);
    }
    if args[1] == "power" {
        return power::run(input);
    }
    if matches!(args[1].as_str(), "timers" | "trace" | "bench") {
        return timing::run(input, &args[1]);
    }
    let mut line = String::new();
    let mut history = History::default();
    let mut looper = Looper::default();
    while input.read_line(&mut line)? > 0 {
        if args[1] == "history" {
            history.line(&line)?
        } else {
            looper.line(&line)?
        }
        line.clear();
    }
    if args[1] == "history" {
        history.report()
    } else {
        looper.report()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn screen_window_and_distinct_uids() {
        let mut h = History::default();
        for row in [
            "01-01 10:00:00.000 090 +screen",
            "01-01 10:00:00.250 090 +state=1:\"sensor:0xa\"",
            "01-01 10:00:00.251 090 +state=2:\"sensor:0xa\"",
            "01-01 10:00:00.260 090 -state=1:\"sensor:0xa\"",
        ] {
            h.line(row).unwrap()
        }
        let s = &h.rows["sensor"];
        assert_eq!(s["1:\"sensor:0xa\""].near_screen, 1);
        assert_eq!(s["1:\"sensor:0xa\""].open, 0);
        assert_eq!(s["2:\"sensor:0xa\""].near_screen, 0);
    }
    #[test]
    fn no_crossing_clock_boundaries() {
        for boundary in ["TIME:", "RESET:TIME:", "090 -screen"] {
            let mut h = History::default();
            h.line("01-01 10:00:00.000 090 +screen").unwrap();
            h.line(&format!("01-01 10:00:00.001 {boundary}")).unwrap();
            h.line("01-01 10:00:00.002 090 +state=1:\"sensor:0xa\"")
                .unwrap();
            assert_eq!(h.rows["sensor"]["1:\"sensor:0xa\""].near_screen, 0)
        }
    }
    #[test]
    fn tags_and_aborted_suspend() {
        let mut h = History::default();
        h.line(r#"01-01 10:00:00.000 090 +wake_lock=u0a1:"foo +screen bar" wake_reason=0:"Abort: pending""#).unwrap();
        h.line(r#"01-01 10:00:00.010 090 -wake_lock=1000:"other" wake_reason=0:"irq""#)
            .unwrap();
        assert_eq!(h.screen_count, 0);
        assert_eq!(h.rows["abort"].len(), 1);
        assert_eq!(h.rows["reason"].len(), 1);
        assert_eq!(h.rows["lock"].len(), 2);
    }
    #[test]
    fn truncated_tag_is_an_error() {
        assert!(History::default()
            .line("01-01 10:00:00.000 090 +wake_lock=1:\"oops")
            .is_err());
    }
    #[test]
    fn distinguish_samples_messages_and_handlers() {
        let mut l = Looper::default();
        for handler in ["A", "B", "A"] {
            l.line(&format!(
                "1000,PowerManagerService,{handler},0x2,false,51,2,100,60,8,7,0,0,0,0"
            ))
            .unwrap();
        }
        assert_eq!(l.0.len(), 2);
        assert_eq!(l.0.values().next(), Some(&[102, 4, 16]));
        assert!(l.line("1000,PowerManagerService,A,0x2,false,51").is_err());
    }
}

#[test]
fn wifi_state_is_explicit() {
    let mut h = History::default();
    for state in ["+wifi_radio", "+wifi", "-wifi", "-wifi_radio"] {
        h.line(&format!(
            r#"01-01 10:00:00.010 090 {state} wake_reason=0:"236 wlan_mbox_irq""#
        ))
        .unwrap()
    }
    assert_eq!(h.wlan, [1, 2, 1])
}
