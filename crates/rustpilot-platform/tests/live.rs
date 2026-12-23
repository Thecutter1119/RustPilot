use rustpilot_core::*;
use rustpilot_platform::Live;
#[test]
fn live_collection() {
    let mut src = Live::default();
    assert!(src.hardware().logical > 0);
    let req = Request {
        processes: Some(3),
        volumes: true,
        gap: false,
    };
    let first = src.collect(req).unwrap();
    assert!(first.cpu_pct.is_none());
    assert!(first.total.is_some());
    assert!(
        first
            .network
            .values()
            .all(|t| t.input_bytes_per_s.is_none())
    );
    assert!(first.processes.unwrap().len() <= 3);
    std::thread::sleep(std::time::Duration::from_secs(1));
    let second = src.collect(req).unwrap();
    assert!(second.cpu_pct.is_some());
    assert!(second.own_ram.is_some());
    let gap = src.collect(Request { gap: true, ..req }).unwrap();
    assert!(gap.network.values().all(|t| t.input_bytes_per_s.is_none()));
}

#[test]
#[ignore = "Ensayo manual de 10 minutos con el SO real"]
fn resident_memory_soak() {
    let mut src = Live::default();
    let mut baseline = 0;
    for i in 0..=300 {
        let m = src
            .collect(Request {
                processes: (i % 5 == 0).then_some(5),
                volumes: i % 8 == 0,
                gap: false,
            })
            .unwrap();
        let bytes = m.own_ram.unwrap();
        if i == 30 {
            baseline = bytes
        }
        if i > 30 {
            assert!(
                bytes <= baseline + 16 * 1024 * 1024,
                "RSS creció de {baseline} a {bytes}"
            )
        }
        if i < 300 {
            std::thread::sleep(std::time::Duration::from_secs(2))
        }
    }
}
