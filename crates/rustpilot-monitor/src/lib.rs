#![forbid(unsafe_code)]
use rustpilot_core::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    io::{self, Write},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub mode: String,
    pub idle: u64,
    pub normal: u64,
    pub intensive: u64,
    pub process_seconds: u64,
    pub volume_seconds: u64,
    pub top: usize,
    pub history_seconds: u64,
    pub capacity: usize,
    pub history_bytes: usize,
}
impl Config {
    pub fn interval(&self, mode: &str) -> Result<Duration, String> {
        let s = match mode {
            "idle" => self.idle,
            "normal" => self.normal,
            "intensive" => self.intensive,
            _ => mode.parse().map_err(|_| "Modo o intervalo inválido")?,
        };
        if !(1..=3600).contains(&s) {
            return Err("Intervalo permitido 1..3600 s".into());
        }
        Ok(Duration::from_secs(s))
    }
}
struct Entry {
    at: Duration,
    data: Box<[u8]>,
}
pub struct History {
    items: VecDeque<Entry>,
    limit: usize,
    window: Duration,
    budget: usize,
    bytes: usize,
}
impl History {
    pub fn new(limit: usize, seconds: u64, budget: usize) -> Result<Self, String> {
        if !(1..=100000).contains(&limit)
            || seconds == 0
            || budget < limit * size_of::<Entry>() + 128
        {
            return Err("Límites de historial inválidos".into());
        }
        let items = VecDeque::with_capacity(limit);
        Ok(Self {
            items,
            limit,
            window: Duration::from_secs(seconds),
            budget,
            bytes: limit * size_of::<Entry>(),
        })
    }
    fn pop(&mut self) {
        if let Some(e) = self.items.pop_front() {
            self.bytes -= e.data.len()
        }
    }
    pub fn expire(&mut self, now: Duration) {
        while self
            .items
            .front()
            .is_some_and(|e| now.saturating_sub(e.at) >= self.window)
        {
            self.pop()
        }
    }
    pub fn push(&mut self, s: &Sample) -> Result<(), String> {
        let at = Duration::from_millis(
            s.elapsed_ms
                .try_into()
                .map_err(|_| "Tiempo fuera de rango")?,
        );
        if self.items.back().is_some_and(|e| at < e.at) {
            return Err("Tiempo regresivo".into());
        }
        self.expire(at);
        let data = serde_json::to_vec(s)
            .map_err(|e| e.to_string())?
            .into_boxed_slice();
        if data.len() > self.budget - self.limit * size_of::<Entry>() {
            return Err("Muestra mayor que el presupuesto".into());
        }
        while self.items.len() >= self.limit || self.bytes + data.len() > self.budget {
            self.pop()
        }
        self.bytes += data.len();
        self.items.push_back(Entry { at, data });
        Ok(())
    }
    pub fn bytes(&self) -> usize {
        self.bytes
    }
    pub fn count(&self) -> usize {
        self.items.len()
    }
    pub fn latest(&self) -> Option<&[u8]> {
        self.items.back().map(|e| e.data.as_ref())
    }
    pub fn range(&self, start: Duration, end: Duration) -> impl Iterator<Item = &[u8]> {
        self.items
            .iter()
            .filter(move |e| e.at >= start && e.at <= end)
            .map(|e| e.data.as_ref())
    }
    pub fn export(&self, mut out: impl Write, start: Duration, end: Duration) -> io::Result<()> {
        out.write_all(b"[")?;
        for (i, b) in self.range(start, end).enumerate() {
            if i > 0 {
                out.write_all(b",")?
            }
            out.write_all(b)?
        }
        out.write_all(b"]\n")?;
        out.flush()
    }
}
#[derive(Default, Serialize)]
pub struct Stats {
    pub samples: u64,
    pub errors: u64,
    pub overruns: u64,
    pub cpu_avg: Option<f64>,
    pub cpu_peak: Option<f32>,
    pub ram_peak: Option<u64>,
    pub capture_max_us: u128,
    #[serde(skip)]
    weight: f64,
}
pub struct Monitor<S> {
    pub source: S,
    pub history: History,
    pub stats: Stats,
    pub interval: Duration,
    config: Config,
    next: Duration,
    proc_due: Duration,
    disk_due: Duration,
    last: Option<Duration>,
    overrun: bool,
}
impl<S: Source> Monitor<S> {
    pub fn new(source: S, c: Config) -> Result<Self, String> {
        for s in [
            c.idle,
            c.normal,
            c.intensive,
            c.process_seconds,
            c.volume_seconds,
        ] {
            c.interval(&s.to_string())?;
        }
        if !(1..=100).contains(&c.top) {
            return Err("top debe estar entre 1 y 100".into());
        }
        Ok(Self {
            source,
            history: History::new(c.capacity, c.history_seconds, c.history_bytes)?,
            stats: Stats::default(),
            interval: c.interval(&c.mode)?,
            config: c,
            next: Duration::ZERO,
            proc_due: Duration::ZERO,
            disk_due: Duration::ZERO,
            last: None,
            overrun: false,
        })
    }
    pub fn change(&mut self, mode: &str, now: Duration) -> Result<(), String> {
        self.interval = self.config.interval(mode)?;
        self.next = now + self.interval;
        Ok(())
    }
    pub fn wait(&self, now: Duration) -> Duration {
        self.next.saturating_sub(now)
    }
    pub fn tick(&mut self, at: Duration) -> Result<Option<Sample>, String> {
        if at < self.next {
            return Ok(None);
        }
        let start = Instant::now();
        let gap = self.overrun || self.last.is_some() && at > self.next + self.interval / 2;
        let req = Request {
            processes: (at >= self.proc_due).then_some(self.config.top),
            volumes: at >= self.disk_due,
            gap,
        };
        if req.processes.is_some() {
            self.proc_due = at + Duration::from_secs(self.config.process_seconds)
        }
        if req.volumes {
            self.disk_due = at + Duration::from_secs(self.config.volume_seconds)
        }
        let unix_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_millis();
        let mut m = self.source.collect(req).unwrap_or_else(|e| Metrics {
            errors: vec![e],
            ..Default::default()
        });
        let took = start.elapsed();
        let st = &mut self.stats;
        self.next = at + self.interval;
        self.overrun = took >= self.interval;
        if self.overrun {
            st.overruns += 1;
            m.errors.push("Captura excedió intervalo".into());
            self.next += took
        }
        if let (Some(cpu), Some(prev)) = (m.own_cpu_pct, self.last) {
            let w = at.saturating_sub(prev).as_secs_f64();
            if w > 0. {
                st.cpu_avg = Some(
                    (st.cpu_avg.unwrap_or_default() * st.weight + cpu as f64 * w) / (st.weight + w),
                );
                st.weight += w;
                st.cpu_peak = Some(st.cpu_peak.unwrap_or_default().max(cpu))
            }
        }
        self.last = Some(at);
        st.ram_peak = st.ram_peak.max(m.own_ram);
        st.samples += 1;
        st.errors += m.errors.len() as u64;
        st.capture_max_us = st.capture_max_us.max(took.as_micros());
        let s = Sample {
            seq: st.samples,
            elapsed_ms: at.as_millis(),
            unix_ms,
            capture_us: took.as_micros(),
            gap,
            metrics: m,
        };
        if let Err(e) = self.history.push(&s) {
            st.errors += 1;
            return Err(e);
        }
        Ok(Some(s))
    }
}
