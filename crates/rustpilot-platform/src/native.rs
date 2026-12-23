//! Los handles PDH pertenecen a una sola consulta en el hilo de captura.
use rustpilot_core::{Metrics, Process};
use windows::{
    Win32::{
        Foundation::{CloseHandle, FILETIME},
        System::{Performance::*, ProcessStatus::*, Threading::*},
    },
    core::PCWSTR,
};

pub fn io(p: &mut Process) -> Result<(), String> {
    // SAFETY: se solicita solo consulta, sin herencia. Se cierra incluso si falla una lectura.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p.pid) }
        .map_err(|e| e.to_string())?;
    let [mut created, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
    let mut data = IO_COUNTERS::default();
    // SAFETY: handle abierto, buffers de salida distintos y válidos durante ambas llamadas.
    let result = unsafe {
        GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user)
            .and_then(|_| GetProcessIoCounters(handle, &mut data))
    };
    // SAFETY: este es el único propietario del handle y su último uso.
    unsafe { CloseHandle(handle) }.map_err(|e| e.to_string())?;
    result.map_err(|e| e.to_string())?;
    let stamp = ((created.dwHighDateTime as u64) << 32) | created.dwLowDateTime as u64;
    if (stamp / 10_000_000).checked_sub(11_644_473_600) != p.created_unix_s
        || p.created_unix_s.is_none()
    {
        return Err("PID cambiado o inaccesible".into());
    }
    p.read_ops = Some(data.ReadOperationCount);
    p.write_ops = Some(data.WriteOperationCount);
    p.read_bytes = Some(data.ReadTransferCount);
    p.written_bytes = Some(data.WriteTransferCount);
    Ok(())
}
const NAMES: [&str; 5] = [
    "% Idle Time",
    "Disk Reads/sec",
    "Disk Writes/sec",
    "Avg. Disk sec/Read",
    "Avg. Disk sec/Write",
];
pub struct Pdh {
    query: Option<PDH_HQUERY>,
    counters: Vec<(usize, PDH_HCOUNTER)>,
    errors: Vec<String>,
    primed: bool,
}
impl Default for Pdh {
    fn default() -> Self {
        let mut s = Self {
            query: None,
            counters: vec![],
            errors: vec![],
            primed: false,
        };
        let mut q = PDH_HQUERY::default();
        // SAFETY: origen local nulo y almacenamiento inicializado para el handle.
        let code = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut q) };
        if code != 0 {
            s.errors.push(format!("PdhOpenQuery {code:#x}"));
            return s;
        }
        s.query = Some(q);
        for (i, name) in NAMES.iter().enumerate() {
            let path: Vec<u16> = format!("\\PhysicalDisk(*)\\{name}\0")
                .encode_utf16()
                .collect();
            let mut c = PDH_HCOUNTER::default();
            // SAFETY: consulta viva y ruta UTF-16 terminada en cero hasta que PDH la copia.
            let code = unsafe { PdhAddEnglishCounterW(q, PCWSTR(path.as_ptr()), 0, &mut c) };
            if code == 0 {
                s.counters.push((i, c))
            } else {
                s.errors.push(format!("{name} {code:#x}"))
            }
        }
        s
    }
}
impl Drop for Pdh {
    fn drop(&mut self) {
        if let Some(q) = self.query.take() {
            // SAFETY: cierre único de la consulta y sus contadores asociados.
            unsafe {
                PdhCloseQuery(q);
            }
        }
    }
}
impl Pdh {
    pub fn collect(&mut self, m: &mut Metrics, ready: bool) {
        let mut info = PERFORMANCE_INFORMATION::default();
        // SAFETY: el tamaño corresponde exactamente a la estructura de salida.
        match unsafe { GetPerformanceInfo(&mut info, size_of_val(&info) as u32) } {
            Ok(()) => {
                m.commit = info
                    .CommitTotal
                    .checked_mul(info.PageSize)
                    .map(|n| n as u64);
                m.commit_limit = info
                    .CommitLimit
                    .checked_mul(info.PageSize)
                    .map(|n| n as u64)
            }
            Err(e) => m.errors.push(e.to_string()),
        }
        m.errors.extend(self.errors.iter().cloned());
        let Some(q) = self.query else { return };
        // SAFETY: consulta abierta y acceso exclusivo.
        let status = unsafe { PdhCollectQueryData(q) };
        let previous = self.primed;
        self.primed = status == 0;
        if status != 0 {
            m.errors.push(format!("PdhCollect {status:#x}"));
            return;
        }
        if !ready || !previous {
            return;
        }
        for &(i, c) in &self.counters {
            if let Err(code) = Self::read(c, i, m) {
                m.errors.push(format!("{} {code:#x}", NAMES[i]))
            }
        }
    }
    fn read(c: PDH_HCOUNTER, i: usize, m: &mut Metrics) -> Result<(), u32> {
        let (mut bytes, mut count) = (0, 0);
        // PDH_FMT_NOCAP100 (pdh.h), ausente en windows 0.62.
        let flags = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);
        // SAFETY: consulta de tamaño sin buffer para contador vivo.
        let code = unsafe { PdhGetFormattedCounterArrayW(c, flags, &mut bytes, &mut count, None) };
        if code != PDH_MORE_DATA || bytes == 0 || bytes > 4_194_304 {
            return Err(code);
        }
        type Item = PDH_FMT_COUNTERVALUE_ITEM_W;
        let mut buf = vec![Item::default(); (bytes as usize).div_ceil(size_of::<Item>())];
        // SAFETY: memoria alineada para Item con al menos bytes disponibles, sin mover hasta leer nombres.
        let code = unsafe {
            PdhGetFormattedCounterArrayW(c, flags, &mut bytes, &mut count, Some(buf.as_mut_ptr()))
        };
        if code != 0 {
            return Err(code);
        }
        for item in buf.iter().take(count as usize) {
            if item.szName.is_null() {
                continue;
            }
            // SAFETY: en éxito PDH proporciona nombres terminados en cero dentro del buffer vivo.
            let name = unsafe { item.szName.to_string() }.map_err(|_| PDH_INVALID_DATA)?;
            if name == "_Total" {
                continue;
            }
            let v = item.FmtValue;
            if v.CStatus > 1 {
                m.errors
                    .push(format!("{name} {} {:#x}", NAMES[i], v.CStatus));
                continue;
            }
            // SAFETY: PDH_FMT_DOUBLE selecciona el miembro doubleValue en resultados válidos.
            let x = unsafe { v.Anonymous.doubleValue };
            if !x.is_finite() || x < 0. {
                continue;
            }
            let d = m.physical.entry(name).or_default();
            match i {
                0 => d.busy_pct = Some((100. - x).clamp(0., 100.)),
                1 => d.reads_per_s = Some(x),
                2 => d.writes_per_s = Some(x),
                3 if d.reads_per_s.is_some_and(|r| r > 0.) => d.read_ms = Some(x * 1000.),
                4 if d.writes_per_s.is_some_and(|w| w > 0.) => d.write_ms = Some(x * 1000.),
                _ => {}
            }
        }
        Ok(())
    }
}
