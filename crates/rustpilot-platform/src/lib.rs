use rustpilot_core::*;
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System};
#[cfg(windows)]
mod native;

#[derive(Default)]
struct Counters(HashMap<String, (Instant, u64, u64)>);
impl Counters {
    fn update(&mut self, id: &str, a: u64, b: u64) -> Traffic {
        let now = Instant::now();
        let mut t = Traffic {
            input_bytes: Some(a),
            output_bytes: Some(b),
            ..Default::default()
        };
        if let Some((old, x, y)) = self.0.insert(id.into(), (now, a, b)) {
            t.input_bytes_per_s = rate(x, a, now - old);
            t.output_bytes_per_s = rate(y, b, now - old);
        }
        t
    }
}
pub struct Live {
    hw: Hardware,
    sys: System,
    own: System,
    net: Networks,
    disks: Disks,
    nc: Counters,
    dc: Counters,
    warm: bool,
    ids: HashSet<(u32, u64)>,
    #[cfg(windows)]
    pdh: native::Pdh,
}
fn positive(x: u64) -> Option<u64> {
    (x > 0).then_some(x)
}
impl Default for Live {
    fn default() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_all();
        sys.refresh_memory();
        let hw = Hardware {
            os: System::long_os_version(),
            version: System::kernel_version(),
            arch: System::cpu_arch(),
            cpu: sys.cpus().first().map(|c| c.brand().into()),
            physical: System::physical_core_count(),
            logical: sys.cpus().len(),
            ram_bytes: positive(sys.total_memory()),
        };
        Self {
            hw,
            sys,
            own: System::new(),
            net: Networks::new(),
            disks: Disks::new(),
            nc: Default::default(),
            dc: Default::default(),
            warm: false,
            ids: Default::default(),
            #[cfg(windows)]
            pdh: Default::default(),
        }
    }
}
fn refresh(sys: &mut System, which: ProcessesToUpdate<'_>) {
    sys.refresh_processes_specifics(
        which,
        true,
        ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .without_tasks(),
    );
}
impl Live {
    fn processes(&mut self, n: usize, m: &mut Metrics) {
        refresh(&mut self.sys, ProcessesToUpdate::All);
        let mut ids = HashSet::new();
        let mut rows = Vec::new();
        for p in self.sys.processes().values() {
            let pid = p.pid().as_u32();
            let start = p.start_time();
            let valid = start > 0 && self.ids.contains(&(pid, start));
            ids.insert((pid, start));
            let mut row = Process {
                pid,
                created_unix_s: positive(start),
                runtime_s: positive(start).map(|_| p.run_time()),
                name: p.name().to_string_lossy().into_owned(),
                cpu_pct: valid.then(|| p.cpu_usage() / self.hw.logical.max(1) as f32),
                ram_bytes: positive(p.memory()),
                ..Default::default()
            };
            if start == 0 {
                row.error = Some("Identidad incompleta".into())
            }
            #[cfg(not(windows))]
            {
                let d = p.disk_usage();
                row.read_bytes = positive(d.total_read_bytes);
                row.written_bytes = positive(d.total_written_bytes);
            }
            rows.push(row);
        }
        self.ids = ids;
        rows.sort_unstable_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.ram_bytes.cmp(&a.ram_bytes))
                .then(a.pid.cmp(&b.pid))
        });
        rows.truncate(n);
        #[cfg(windows)]
        for p in &mut rows {
            if let Err(e) = native::io(p) {
                p.error = Some(e)
            }
        }
        if rows.is_empty() {
            m.errors.push("Sin procesos visibles".into())
        }
        for p in &rows {
            if let Some(e) = &p.error {
                m.errors.push(format!("PID {} {e}", p.pid))
            }
        }
        m.processes = Some(rows);
    }
}
impl Source for Live {
    fn hardware(&self) -> &Hardware {
        &self.hw
    }
    fn collect(&mut self, r: Request) -> Result<Metrics, String> {
        if r.gap {
            self.nc.0.clear();
            self.dc.0.clear();
            self.ids.clear()
        }
        let ready = self.warm && !r.gap;
        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        let s = &self.sys;
        let mut m = Metrics {
            uptime_s: Some(System::uptime()),
            cpu_pct: (ready && !s.cpus().is_empty()).then(|| s.global_cpu_usage()),
            cores_pct: s
                .cpus()
                .iter()
                .map(|c| ready.then(|| c.cpu_usage()))
                .collect(),
            mhz: s.cpus().iter().map(|c| positive(c.frequency())).collect(),
            total: positive(s.total_memory()),
            ..Default::default()
        };
        if let Some(total) = m.total {
            m.available = Some(s.available_memory());
            m.used = Some(s.used_memory());
            m.ram_pct = Some(100. * s.used_memory() as f64 / total as f64);
            m.swap_total = Some(s.total_swap());
            m.swap_used = Some(s.used_swap())
        } else {
            m.errors.push("RAM no disponible".into())
        }
        let pid = Pid::from_u32(std::process::id());
        refresh(&mut self.own, ProcessesToUpdate::Some(&[pid]));
        if let Some(p) = self.own.process(pid) {
            m.own_ram = positive(p.memory());
            m.own_cpu_pct = ready.then(|| p.cpu_usage() / self.hw.logical.max(1) as f32)
        } else {
            m.errors.push("Proceso propio inaccesible".into())
        }
        self.net.refresh(true);
        for (k, v) in &self.net {
            m.network.insert(
                k.clone(),
                self.nc.update(k, v.total_received(), v.total_transmitted()),
            );
        }
        self.nc.0.retain(|k, _| m.network.contains_key(k));
        if m.network.is_empty() {
            m.errors.push("Sin interfaces visibles".into())
        }
        if r.volumes {
            self.disks.refresh(true);
            for d in &self.disks {
                let key = d.mount_point().to_string_lossy().into_owned();
                let u = d.usage();
                let io = if u.total_read_bytes == 0 && u.total_written_bytes == 0 {
                    self.dc.0.remove(&key);
                    Traffic::default()
                } else {
                    self.dc
                        .update(&key, u.total_read_bytes, u.total_written_bytes)
                };
                m.volumes.insert(
                    key,
                    Volume {
                        capacity: positive(d.total_space()),
                        free: positive(d.total_space()).map(|_| d.available_space()),
                        io,
                    },
                );
            }
            self.dc.0.retain(|k, _| m.volumes.contains_key(k));
            if m.volumes.is_empty() {
                m.errors.push("Sin volúmenes visibles".into())
            }
        }
        if let Some(n) = r.processes {
            self.processes(n, &mut m)
        }
        #[cfg(windows)]
        self.pdh.collect(&mut m, ready);
        self.warm = true;
        Ok(m)
    }
}
