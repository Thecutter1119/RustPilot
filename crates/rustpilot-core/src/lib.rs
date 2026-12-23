#![forbid(unsafe_code)]
use serde::Serialize;
use std::{collections::BTreeMap, time::Duration};

#[derive(Debug, Serialize, Default)]
pub struct Hardware {
    pub os: Option<String>,
    pub version: Option<String>,
    pub arch: String,
    pub cpu: Option<String>,
    pub physical: Option<usize>,
    pub logical: usize,
    pub ram_bytes: Option<u64>,
}
#[derive(Debug, Serialize, Default)]
pub struct Process {
    pub pid: u32,
    pub created_unix_s: Option<u64>,
    pub name: String,
    pub cpu_pct: Option<f32>,
    pub ram_bytes: Option<u64>,
    pub runtime_s: Option<u64>,
    pub read_bytes: Option<u64>,
    pub written_bytes: Option<u64>,
    pub read_ops: Option<u64>,
    pub write_ops: Option<u64>,
    pub error: Option<String>,
}
#[derive(Debug, Default, Serialize)]
pub struct Traffic {
    pub input_bytes: Option<u64>,
    pub output_bytes: Option<u64>,
    pub input_bytes_per_s: Option<f64>,
    pub output_bytes_per_s: Option<f64>,
}
#[derive(Debug, Default, Serialize)]
pub struct Volume {
    pub capacity: Option<u64>,
    pub free: Option<u64>,
    pub io: Traffic,
}
#[derive(Debug, Default, Serialize)]
pub struct Physical {
    pub busy_pct: Option<f64>,
    pub reads_per_s: Option<f64>,
    pub writes_per_s: Option<f64>,
    pub read_ms: Option<f64>,
    pub write_ms: Option<f64>,
}
#[derive(Debug, Default, Serialize)]
pub struct Metrics {
    pub uptime_s: Option<u64>,
    pub cpu_pct: Option<f32>,
    pub cores_pct: Vec<Option<f32>>,
    pub mhz: Vec<Option<u64>>,
    pub total: Option<u64>,
    pub available: Option<u64>,
    pub used: Option<u64>,
    pub ram_pct: Option<f64>,
    pub swap_total: Option<u64>,
    pub swap_used: Option<u64>,
    pub commit: Option<u64>,
    pub commit_limit: Option<u64>,
    pub volumes: BTreeMap<String, Volume>,
    pub physical: BTreeMap<String, Physical>,
    pub network: BTreeMap<String, Traffic>,
    pub processes: Option<Vec<Process>>,
    pub own_cpu_pct: Option<f32>,
    pub own_ram: Option<u64>,
    pub errors: Vec<String>,
}
#[derive(Debug, Serialize)]
pub struct Sample {
    pub seq: u64,
    pub unix_ms: u128,
    pub elapsed_ms: u128,
    pub capture_us: u128,
    pub gap: bool,
    pub metrics: Metrics,
}
#[derive(Clone, Copy)]
pub struct Request {
    pub processes: Option<usize>,
    pub volumes: bool,
    pub gap: bool,
}
pub trait Source {
    fn hardware(&self) -> &Hardware;
    fn collect(&mut self, request: Request) -> Result<Metrics, String>;
}
pub fn rate(prev: u64, current: u64, dt: Duration) -> Option<f64> {
    if dt.is_zero() {
        return None;
    }
    Some(current.checked_sub(prev)? as f64 / dt.as_secs_f64())
}
#[test]
fn rates() {
    assert_eq!(rate(1, 21, Duration::from_millis(500)), Some(40.));
    assert_eq!(rate(2, 1, Duration::from_secs(1)), None);
    assert_eq!(rate(1, 1, Duration::ZERO), None);
}
