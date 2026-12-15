// Android checkin v9: awl is a UID union; wl's partial block contains
// both pooled duration and actual duration. Never substitute one for the other.
use super::invalid;
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
};

#[derive(Default, Debug)]
struct Uid {
    union: Option<u64>,
    // actual duration in ms, partial lock count
    tags: BTreeMap<String, (u64, u64)>,
}
#[derive(Default)]
struct Snapshot(BTreeMap<u32, Uid>);

fn number(s: &str) -> io::Result<u64> {
    s.parse().map_err(|_| invalid("invalid checkin counter"))
}
impl Snapshot {
    fn read(reader: impl BufRead) -> io::Result<Self> {
        let mut data = Self::default();
        for line in reader.lines() {
            let line = line?;
            let f: Vec<_> = line.split(',').collect();
            if !matches!(f.get(3), Some(&"wl" | &"awl")) || f.get(2) != Some(&"l") {
                continue;
            }
            if f[0] != "9" {
                return Err(invalid("unsupported checkin version"));
            }
            let uid = f[1].parse().map_err(|_| invalid("invalid UID"))?;
            let entry = data.0.entry(uid).or_default();
            if f[3] == "awl" {
                if f.len() != 6 || entry.union.replace(number(f[4])?).is_some() {
                    return Err(invalid("invalid or duplicate awl"));
                }
            } else {
                // The fixed suffix ends in full, partial, background partial and window groups.
                if f.len() < 29 {
                    return Err(invalid("short wl record"));
                }
                let at = f.len() - 24;
                let suffix = &f[at..];
                if [suffix[1], suffix[7], suffix[13], suffix[19]] != ["f", "p", "bp", "w"] {
                    return Err(invalid("unsupported wl layout"));
                }
                let key = f[4..at].join(",");
                let value = (number(suffix[11])?, number(suffix[8])?);
                if entry.tags.insert(key, value).is_some() {
                    return Err(invalid("ambiguous duplicate wl tag"));
                }
            }
        }
        if !data.0.values().any(|e| e.union.is_some()) {
            return Err(invalid("no awl counters"));
        }
        Ok(data)
    }
}

fn delta(a: u64, b: u64) -> io::Result<u64> {
    b.checked_sub(a)
        .ok_or_else(|| invalid("counter decreased, check reset and snapshot order"))
}

#[derive(Default, Debug)]
struct Diff {
    union: u64,
    actual: u64,
    tags: BTreeMap<String, (u64, u64)>,
}
fn compare(a: &Snapshot, b: &Snapshot) -> io::Result<BTreeMap<u32, Diff>> {
    let mut result = BTreeMap::new();
    if a.0.keys().any(|k| !b.0.contains_key(k)) {
        return Err(invalid("UID disappeared"));
    }
    for (&uid, end) in &b.0 {
        let empty = Uid::default();
        let start = a.0.get(&uid).unwrap_or(&empty);
        if start.tags.keys().any(|k| !end.tags.contains_key(k)) {
            return Err(invalid("tag disappeared"));
        }
        let mut diff = Diff::default();
        for (tag, &(ms, count)) in &end.tags {
            let (old, n) = start.tags.get(tag).copied().unwrap_or_default();
            let pair = (delta(old, ms)?, delta(n, count)?);
            if pair != (0, 0) {
                diff.actual = diff
                    .actual
                    .checked_add(pair.0)
                    .ok_or_else(|| invalid("duration overflow"))?;
                diff.tags.insert(tag.clone(), pair);
            }
        }
        if end.union.is_none() && (start.union.is_some() || !diff.tags.is_empty()) {
            return Err(invalid("missing UID aggregate"));
        }
        diff.union = delta(start.union.unwrap_or(0), end.union.unwrap_or(0))?;
        if diff.union != 0 || !diff.tags.is_empty() {
            result.insert(uid, diff);
        }
    }
    Ok(result)
}
pub fn run(before: impl BufRead, after: impl BufRead) -> io::Result<()> {
    let changes = compare(&Snapshot::read(before)?, &Snapshot::read(after)?)?;
    println!("uid\tawl_ms\ttag_sum_ms\ttag_sum_minus_awl_ms\ttag\tactual_ms\tcount");
    for (uid, d) in changes {
        println!(
            "{uid}\t{}\t{}\t{}\t-\t-\t-",
            d.union,
            d.actual,
            i128::from(d.actual) - i128::from(d.union)
        );
        for (key, (ms, n)) in d.tags {
            println!("{uid}\t-\t-\t-\t{}\t{ms}\t{n}", key.replace('\t', " "));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(tag: &str, ms: u64) -> String {
        format!("9,1000,l,wl,{tag},0,f,0,0,0,0,12,p,3,0,10,{ms},0,bp,0,0,0,0,0,w,0,0,0,0\n")
    }
    fn snap(total: u64, rows: &str) -> Snapshot {
        Snapshot::read(format!("9,1000,l,awl,{total},0\n{rows}").as_bytes()).unwrap()
    }
    #[test]
    fn union_separate_from_pooled_and_overlapping_tags() {
        let a = snap(20, &row("a,b", 20));
        let b = snap(29, &(row("a,b", 28) + &row("c", 6)));
        let d = compare(&a, &b).unwrap();
        assert_eq!((d[&1000].union, d[&1000].actual), (9, 14));
        assert_eq!(d[&1000].tags["a,b"], (8, 0));
    }
    #[test]
    fn no_invented_delta_after_reset_or_missing_rows() {
        assert!(compare(&snap(9, ""), &snap(1, "")).is_err());
        assert!(compare(&snap(9, &row("x", 9)), &snap(10, "")).is_err());
        assert!(Snapshot::read("9,1000,l,wl,x,1,p".as_bytes()).is_err());
    }
    #[test]
    fn identical_dump_empty() {
        let a = snap(4, &row("n", 4));
        assert!(compare(&a, &a).unwrap().is_empty())
    }
}
