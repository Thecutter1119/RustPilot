#![forbid(unsafe_code)]
use clap::{Parser, Subcommand};
use rustpilot_core::*;
use rustpilot_monitor::*;
use rustpilot_platform::Live;
use std::{
    error::Error,
    fs::{self, OpenOptions},
    io::{self, BufRead, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};
type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Parser)]
#[command(
    name = "rustpilot",
    version,
    about = "Monitor local. En monitor escribe history, export, mode o quit."
)]
struct Args {
    #[arg(long)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    Info,
    Processes {
        #[arg(long,default_value_t=10,value_parser=clap::value_parser!(u64).range(1..=100))]
        top: u64,
    },
    Monitor {
        #[arg(long, conflicts_with = "mode")]
        interval: Option<u64>,
        #[arg(long)]
        mode: Option<String>,
        #[arg(long)]
        json: bool,
    },
    Benchmark {
        #[arg(long,default_value_t=60,value_parser=clap::value_parser!(u64).range(1..=86400))]
        duration: u64,
    },
}
fn print_json(value: &impl serde::Serialize) -> Result<()> {
    let mut out = io::stdout().lock();
    serde_json::to_writer(&mut out, value)?;
    writeln!(out)?;
    Ok(())
}
fn input() -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::sync_channel(1);
    let owner = thread::current();
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut reader = stdin.lock();
        loop {
            let mut line = String::new();
            use std::io::Read;
            match reader.by_ref().take(1025).read_line(&mut line) {
                Ok(0) => break,
                Ok(_) if line.len() > 1024 => {
                    eprintln!("Entrada demasiado larga, consola desactivada");
                    break;
                }
                Ok(_) => {
                    if tx.send(line).is_err() {
                        break;
                    }
                    owner.unpark();
                }
                Err(e) => {
                    eprintln!("{e}");
                    break;
                }
            }
        }
    });
    rx
}
fn command(m: &mut Monitor<Live>, line: &str, now: Duration) -> Result<bool> {
    m.history.expire(now);
    let words: Vec<_> = line.split_whitespace().collect();
    let args = words.strip_prefix(&["rustpilot"]).unwrap_or(&words);
    match args{
 ["quit"|"exit"]=>return Ok(false),
 ["mode",mode]|["interval",mode]=>{m.change(mode,now)?;eprintln!("Cada {} s",m.interval.as_secs())}
 ["history"]|["history","--seconds",_]=>{
 let secs=args.get(2).map(|s|s.parse()).transpose()?.unwrap_or(60);
 m.history.export(io::stdout().lock(),now.saturating_sub(Duration::from_secs(secs)),now)?;
 }
 ["export"]|["export","--format","json"]|["export","--format","json",_]=>{
 let path=args.get(3).copied().unwrap_or("rustpilot-history.json");
 let f=OpenOptions::new().create_new(true).write(true).open(path)?;
 m.history.export(io::BufWriter::new(f),Duration::ZERO,now)?;eprintln!("Guardado en {path}")
 }
 ["stats"]=>print_json(&m.stats)?,
 _=>return Err("history --seconds 60 | export --format json [archivo] | mode idle/normal/intensive | interval 2 | stats | quit".into())
 }
    Ok(true)
}
fn display(n: Option<f64>) -> String {
    n.map_or_else(|| "—".into(), |x| format!("{x:.2}"))
}
fn main() -> Result<()> {
    let args = Args::parse();
    let cfg: Config = toml::from_str(&match args.config {
        Some(path) => fs::read_to_string(path)?,
        None => include_str!("../../../config/default.toml").into(),
    })?;
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let main = thread::current();
    ctrlc::set_handler(move || {
        flag.store(true, Ordering::Release);
        main.unpark()
    })?;
    let mut src = Live::default();
    let (duration, json, rx) = match args.command {
        Command::Info => {
            let metrics = src.collect(Request {
                processes: None,
                volumes: true,
                gap: false,
            })?;
            return print_json(&serde_json::json!({"hardware":src.hardware(),"metrics":metrics}));
        }
        Command::Processes { top } => {
            let req = Request {
                processes: Some(top as usize),
                volumes: false,
                gap: false,
            };
            src.collect(req)?;
            thread::park_timeout(Duration::from_secs(1));
            if !stop.load(Ordering::Acquire) {
                let m = src.collect(req)?;
                print_json(&serde_json::json!({"processes":m.processes,"errors":m.errors}))?
            }
            return Ok(());
        }
        Command::Monitor {
            interval,
            mode,
            json,
        } => {
            let mut cfg = cfg;
            if let Some(mode) = mode.or_else(|| interval.map(|i| i.to_string())) {
                cfg.mode = mode
            }
            eprintln!(
                "Sesión local · history --seconds 60 | export --format json [archivo] | mode idle/normal/intensive | stats | quit"
            );
            return run(Monitor::new(src, cfg)?, None, json, Some(input()), stop);
        }
        Command::Benchmark { duration } => {
            print_json(&cfg)?;
            (Some(Duration::from_secs(duration)), false, None)
        }
    };
    run(Monitor::new(src, cfg)?, duration, json, rx, stop)
}
fn run(
    mut m: Monitor<Live>,
    duration: Option<Duration>,
    json: bool,
    rx: Option<mpsc::Receiver<String>>,
    stop: Arc<AtomicBool>,
) -> Result<()> {
    print_json(m.source.hardware())?;
    let start = Instant::now();
    while !stop.load(Ordering::Acquire) {
        let now = start.elapsed();
        if duration.is_some_and(|d| now >= d) {
            break;
        }
        if let Some(s) = m.tick(now)? {
            let v = &s.metrics;
            if json {
                print_json(&s)?
            } else {
                writeln!(
                    io::stdout().lock(),
                    "#{} CPU {}% RAM {}% | RustPilot {} MiB {}% | {} µs | {} muestras {} B | {} errores",
                    s.seq,
                    display(v.cpu_pct.map(f64::from)),
                    display(v.ram_pct),
                    display(v.own_ram.map(|b| b as f64 / 1048576.)),
                    display(v.own_cpu_pct.map(f64::from)),
                    s.capture_us,
                    m.history.count(),
                    m.history.bytes(),
                    v.errors.len()
                )?;
                for e in &v.errors {
                    eprintln!("{e}")
                }
            }
        }
        if let Some(Ok(line)) = rx.as_ref().map(|r| r.try_recv()) {
            match command(&mut m, &line, start.elapsed()) {
                Ok(false) => break,
                Err(e) => eprintln!("{e}"),
                _ => {}
            }
            continue;
        }
        let now = start.elapsed();
        let mut wait = m.wait(now);
        if stop.load(Ordering::Acquire) {
            break;
        }
        if let Some(d) = duration {
            wait = wait.min(d.saturating_sub(now))
        }
        thread::park_timeout(wait)
    }
    print_json(
        &serde_json::json!({"stats":m.stats,"elapsed_s":start.elapsed().as_secs_f64(),"stored":m.history.count(),"history_bytes":m.history.bytes()}),
    )
}
