use rustpilot_core::*;
use rustpilot_monitor::*;
use serde_json::Value;
use std::time::Duration;
fn s(t: u64) -> Duration {
    Duration::from_secs(t)
}
#[derive(Default)]
struct Fake {
    hw: Hardware,
    fail: bool,
    calls: Vec<Request>,
}
impl Source for Fake {
    fn hardware(&self) -> &Hardware {
        &self.hw
    }
    fn collect(&mut self, r: Request) -> Result<Metrics, String> {
        self.calls.push(r);
        if self.fail {
            Err("denegado".into())
        } else {
            Ok(Metrics {
                own_cpu_pct: Some(1.),
                ..Default::default()
            })
        }
    }
}
fn session() -> Monitor<Fake> {
    Monitor::new(
        Fake::default(),
        Config {
            mode: "normal".into(),
            idle: 5,
            normal: 2,
            intensive: 1,
            process_seconds: 10,
            volume_seconds: 15,
            top: 3,
            history_seconds: 300,
            capacity: 300,
            history_bytes: 4194304,
        },
    )
    .unwrap()
}
#[test]
fn independent_deadlines() {
    let mut m = session();
    m.tick(s(0)).unwrap();
    assert!(m.tick(s(1)).unwrap().is_none());
    m.change("idle", s(1)).unwrap();
    assert_eq!(m.wait(s(1)), s(5));
    m.tick(s(6)).unwrap();
    m.change("intensive", s(6)).unwrap();
    for i in 7..=15 {
        m.tick(s(i)).unwrap();
    }
    assert_eq!(m.source.calls.iter().filter(|r| r.volumes).count(), 2);
    assert_eq!(
        m.source
            .calls
            .iter()
            .filter(|r| r.processes.is_some())
            .count(),
        2
    );
    assert!(m.change("0", s(15)).is_err());
    assert!(m.tick(s(30)).unwrap().unwrap().gap);
    assert!(m.tick(s(30)).unwrap().is_none());
}
#[test]
fn missing_and_recovery() {
    let mut m = session();
    m.source.fail = true;
    let v = m.tick(s(0)).unwrap().unwrap();
    assert!(v.metrics.cpu_pct.is_none());
    assert_eq!(m.stats.errors, 1);
    m.source.fail = false;
    assert_eq!(m.tick(s(2)).unwrap().unwrap().seq, 2);
    let mut bytes = Vec::new();
    m.history.export(&mut bytes, s(0), s(2)).unwrap();
    let j: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(j[0]["metrics"]["cpu_pct"].is_null());
    assert_eq!(j[0]["metrics"]["errors"][0], "denegado");
    assert_eq!(j[1]["seq"], 2);
}
#[test]
fn rotation_and_expiration() {
    let mut m = session();
    m.history = History::new(3, 10, 8192).unwrap();
    for i in 0..5 {
        m.tick(s(2 * i)).unwrap();
    }
    assert_eq!(m.history.count(), 3);
    assert_eq!(m.history.range(s(4), s(6)).count(), 2);
    let j: Value = serde_json::from_slice(m.history.latest().unwrap()).unwrap();
    assert_eq!(j["seq"], 5);
    m.history.expire(s(16));
    assert_eq!(m.history.count(), 1);
    m.history.expire(s(18));
    assert!(m.history.latest().is_none());
}
#[test]
fn oversized_sample() {
    let mut m = session();
    m.history = History::new(1, 300, 256).unwrap();
    assert!(m.tick(s(0)).is_err());
    assert_eq!(m.stats.errors, 1);
    assert_eq!(m.history.count(), 0)
}
#[test]
fn long_session() {
    let mut m = session();
    m.history = History::new(300, 300, 32768).unwrap();
    for i in 0..50000 {
        m.tick(s(i * 2)).unwrap();
        m.source.calls.clear();
        assert!(m.history.bytes() <= 32768);
    }
    assert!((1..150).contains(&m.history.count()));
    assert_eq!(m.stats.samples, 50000)
}
