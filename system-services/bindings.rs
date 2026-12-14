// Service binding accounting. Process and service IDs denote incarnations,
// not reusable PIDs or component names. No framework callbacks are invoked.
use super::invalid;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead};

const AUTO_CREATE: u64 = 1;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Binding {
    pub client: u64,
    pub app_binding: u64,
    pub connection: u64,
    pub service: u64,
    pub flags: u64,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub records: usize,
    pub auto_create: usize,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Removal {
    pub records: usize,
    pub last_auto_create: usize,
    pub last_binding: usize,
}
#[derive(Clone, Copy)]
struct Group {
    app_binding: u64,
    connection: u64,
    service: u64,
    flags: u64,
    records: usize,
}
#[derive(Clone, Default)]
pub struct Registry {
    clients: BTreeMap<u64, Vec<Group>>,
    services: BTreeMap<u64, Counts>,
}
impl Registry {
    pub fn bind(&mut self, b: Binding) {
        let groups = self.clients.entry(b.client).or_default();
        if let Some(g) = groups.iter_mut().find(|g| {
            g.app_binding == b.app_binding
                && g.connection == b.connection
                && g.service == b.service
                && g.flags == b.flags
        }) {
            g.records += 1;
        } else {
            groups.push(Group {
                app_binding: b.app_binding,
                connection: b.connection,
                service: b.service,
                flags: b.flags,
                records: 1,
            });
        }
        let c = self.services.entry(b.service).or_default();
        c.records += 1;
        c.auto_create += usize::from(b.flags & AUTO_CREATE != 0);
    }
    pub fn counts(&self, service: u64) -> Counts {
        self.services.get(&service).copied().unwrap_or_default()
    }
    pub fn unbind(&mut self, client: u64, connection: u64) -> Removal {
        self.remove(client, Some(connection))
    }
    pub fn client_died(&mut self, client: u64) -> Removal {
        self.remove(client, None)
    }
    fn remove(&mut self, client: u64, connection: Option<u64>) -> Removal {
        let mut result = Removal::default();
        let Some(groups) = self.clients.get_mut(&client) else {
            return result;
        };
        groups.retain(|g| {
            if connection.is_some_and(|id| id != g.connection) {
                return true;
            }
            let counts = self.services.get_mut(&g.service).unwrap();
            counts.records -= g.records;
            result.records += g.records;
            if g.flags & AUTO_CREATE != 0 {
                counts.auto_create -= g.records;
                result.last_auto_create += usize::from(counts.auto_create == 0)
            }
            if counts.records == 0 {
                self.services.remove(&g.service);
                result.last_binding += 1;
            }
            false
        });
        if groups.is_empty() {
            self.clients.remove(&client);
        }
        result
    }
}

fn hex(v: &str) -> io::Result<u64> {
    u64::from_str_radix(v, 16).map_err(|_| invalid("invalid object identity"))
}
fn identity(s: &str) -> io::Result<u64> {
    hex(s.split_whitespace().next().unwrap_or(""))
}
fn connection(s: &str) -> io::Result<(u64, u64, u64)> {
    let id = identity(s)?;
    let (_, suffix) = s
        .rsplit_once(":@")
        .ok_or_else(|| invalid("missing callback"))?;
    let (token, flags) = suffix
        .split_once(" flags=0x")
        .ok_or_else(|| invalid("missing flags"))?;
    Ok((id, hex(token)?, hex(flags.trim_end_matches('}'))?))
}
#[derive(Default)]
struct Snapshot {
    names: BTreeMap<u64, String>,
    records: BTreeMap<u64, Binding>,
    index: BTreeMap<u64, (u64, u64)>,
}
impl Snapshot {
    fn read(reader: impl BufRead) -> io::Result<Self> {
        let mut s = Self::default();
        let mut pending = None;
        let (mut client, mut service) = (None, None);
        for line in reader.lines() {
            let line = line?;
            if let Some(rest) = line.strip_prefix("  * ServiceRecord{") {
                let id = identity(rest)?;
                let name = rest
                    .split_whitespace()
                    .nth(2)
                    .ok_or_else(|| invalid("missing component"))?;
                if s.names.insert(id, name.to_owned()).is_some() {
                    return Err(invalid("duplicate service identity"));
                }
                service = Some(id);
                client = None;
            } else if let Some(app) = line.trim_start().strip_prefix("* Client AppBindRecord{") {
                let (_, rest) = line
                    .split_once("ProcessRecord{")
                    .ok_or_else(|| invalid("missing client"))?;
                client = Some((identity(rest)?, identity(app)?));
            } else if let Some(rest) = line.strip_prefix("          ConnectionRecord{") {
                let (id, connection, flags) = connection(rest)?;
                let (client, app_binding) = client.ok_or_else(|| invalid("orphan client"))?;
                let record = Binding {
                    client,
                    app_binding,
                    service: service.ok_or_else(|| invalid("orphan service"))?,
                    connection,
                    flags,
                };
                if s.records.insert(id, record).is_some() {
                    return Err(invalid("duplicate connection identity"));
                }
            } else if let Some(rest) = line.strip_prefix("  * ConnectionRecord{") {
                let (id, token, flags) = connection(rest)?;
                if pending.replace(id).is_some() || s.index.insert(id, (token, flags)).is_some() {
                    return Err(invalid("duplicate or incomplete index entry"));
                }
            } else if let Some(app) = line.trim_start().strip_prefix("binding=AppBindRecord{") {
                let id = pending
                    .take()
                    .ok_or_else(|| invalid("orphan index binding"))?;
                if s.records.get(&id).map(|b| b.app_binding) != Some(identity(app)?) {
                    return Err(invalid("client binding mismatch"));
                }
            }
        }
        if pending.is_some()
            || s.records.is_empty()
            || s.records.len() != s.index.len()
            || s.records
                .iter()
                .any(|(id, b)| s.index.get(id) != Some(&(b.connection, b.flags)))
        {
            return Err(invalid(
                "missing or inconsistent ActivityManager connection index",
            ));
        }
        Ok(s)
    }
    fn verify(&self) -> io::Result<Registry> {
        let mut r = Registry::default();
        let mut callbacks = BTreeSet::new();
        for &b in self.records.values() {
            r.bind(b);
            callbacks.insert((b.client, b.connection));
        }
        // Compare every possible single disconnect with the uncompressed rows.
        for (client, connection) in callbacks
            .into_iter()
            .map(|(c, k)| (c, Some(k)))
            .chain(r.clients.keys().map(|&c| (c, None)))
        {
            let mut copy = r.clone();
            let removed = match connection {
                Some(k) => copy.unbind(client, k),
                None => copy.client_died(client),
            };
            let mut expected = BTreeMap::<u64, Counts>::new();
            let mut n = 0;
            for b in self.records.values() {
                if b.client == client && connection.is_none_or(|k| k == b.connection) {
                    n += 1;
                    continue;
                }
                let c = expected.entry(b.service).or_default();
                c.records += 1;
                c.auto_create += usize::from(b.flags & AUTO_CREATE != 0);
            }
            if removed.records != n || copy.services != expected {
                return Err(invalid("registry differs from source records"));
            }
        }
        Ok(r)
    }
}
pub fn run(reader: impl BufRead) -> io::Result<()> {
    let snapshot = Snapshot::read(reader)?;
    let registry = snapshot.verify()?;
    let groups: usize = registry.clients.values().map(Vec::len).sum();
    let callbacks = snapshot
        .records
        .values()
        .map(|b| (b.client, b.connection))
        .collect::<BTreeSet<_>>();
    eprintln!(
        "records={} groups={} clients={} services={} verified_removals={}",
        snapshot.records.len(),
        groups,
        registry.clients.len(),
        registry.services.len(),
        callbacks.len() + registry.clients.len()
    );
    println!("component\trecords\tauto_create\tgroups");
    for (service, c) in &registry.services {
        let n = registry
            .clients
            .values()
            .flatten()
            .filter(|g| g.service == *service)
            .count();
        println!(
            "{}\t{}\t{}\t{}",
            snapshot.names[service], c.records, c.auto_create, n
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn b(client: u64, connection: u64, service: u64, flags: u64) -> Binding {
        Binding {
            app_binding: 0,
            client,
            connection,
            service,
            flags,
        }
    }
    #[test]
    fn separate_intents_are_not_coalesced() {
        let mut r = Registry::default();
        let first = b(1, 2, 3, 1);
        r.bind(first);
        r.bind(Binding {
            app_binding: 42,
            ..first
        });
        assert_eq!(r.clients[&1].len(), 2);
        assert_eq!(r.unbind(1, 2).records, 2);
    }
    #[test]
    fn repeat_and_mixed_flags() {
        let mut r = Registry::default();
        for flags in [1, 1, 0, 3] {
            r.bind(b(1, 2, 3, flags))
        }
        assert_eq!(r.clients[&1].len(), 3);
        assert_eq!(
            r.counts(3),
            Counts {
                records: 4,
                auto_create: 3
            }
        );
        assert_eq!(
            r.unbind(1, 2),
            Removal {
                records: 4,
                last_auto_create: 1,
                last_binding: 1
            }
        );
        assert_eq!(r.client_died(1), Removal::default());
    }
    #[test]
    fn shared_service_and_reused_callback() {
        let mut r = Registry::default();
        for x in [b(1, 2, 3, 1), b(1, 2, 4, 0), b(2, 2, 3, 0), b(1, 5, 4, 1)] {
            r.bind(x)
        }
        assert_eq!(
            r.unbind(1, 2),
            Removal {
                records: 2,
                last_auto_create: 1,
                last_binding: 0
            }
        );
        assert_eq!(r.counts(3).records, 1);
        assert_eq!(r.client_died(1).records, 1);
        assert_eq!(r.counts(4), Counts::default());
        assert_eq!(r.client_died(2).last_binding, 1);
    }
    #[test]
    fn late_client_death_leaves_new_incarnation() {
        let mut r = Registry::default();
        r.bind(b(3, 2, 1, 1));
        r.client_died(3);
        r.bind(b(4, 2, 1, 1));
        assert_eq!(r.client_died(3), Removal::default());
        assert_eq!(r.counts(1).records, 1);
    }
    #[test]
    fn check_both_dump_views() {
        let text="  * ServiceRecord{a u0 pkg/.S c:pkg}\n      * Client AppBindRecord{c ProcessRecord{b 1:client/u0a2}}\n          ConnectionRecord{d u0 CR pkg/.S:@e flags=0x1}\n      ConnectionRecord{d u0 CR pkg/.S:@e flags=0x1}\n";
        assert!(Snapshot::read(text.as_bytes()).is_err());
        let all = format!("{text}  * ConnectionRecord{{d u0 CR pkg/.S:@e flags=0x1}}\n    binding=AppBindRecord{{c pkg/.S:client}}\n");
        assert_eq!(
            Snapshot::read(all.as_bytes())
                .unwrap()
                .verify()
                .unwrap()
                .counts(10)
                .records,
            1
        );
        assert!(Snapshot::read(
            all.replace("binding=AppBindRecord{c", "binding=AppBindRecord{f")
                .as_bytes()
        )
        .is_err());
        assert!(Snapshot::read(all.replacen("0x1", "0x2", 1).as_bytes()).is_err());
    }
}
