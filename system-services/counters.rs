// Fixed state per key. No Android framework, clock, allocation or I/O required.
#[derive(Default, Debug, PartialEq)]
pub struct Counter {
    pub starts: u64,
    pub stops: u64,
    pub open: u64,
    pub unmatched: u64,
    pub near_screen: u64,
}

impl Counter {
    pub fn record(&mut self, start: bool, near_screen: bool) {
        if start {
            self.starts += 1;
            self.open += 1;
            self.near_screen += u64::from(near_screen);
        } else {
            self.stops += 1;
            if self.open > 0 {
                self.open -= 1;
            } else {
                self.unmatched += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_and_missing_starts() {
        let mut c = Counter::default();
        for start in [false, true, true, false] {
            c.record(start, true);
        }
        assert_eq!(
            (c.starts, c.stops, c.open, c.unmatched, c.near_screen),
            (2, 2, 1, 1, 2)
        );
    }
}
