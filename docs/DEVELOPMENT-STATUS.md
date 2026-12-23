# Estado de desarrollo · 0.1.0

Implementación de fase 1 disponible. Aceptación pendiente en Windows 10 y 11 x64.

## Inventario

- Cargo.toml y Cargo.lock fijan el workspace y sus dependencias. Configuración inicial en config/default.toml.
- crates/rustpilot-core/src/lib.rs contiene contratos y tasas. crates/rustpilot-monitor/src/lib.rs contiene planificación, estadísticas, almacenamiento y salida JSON.
- crates/rustpilot-platform/src/lib.rs implementa Live. src/native.rs de ese crate concentra PDH, memoria comprometida y E/S por proceso.
- crates/rustpilot-cli/src/main.rs implementa la sesión. Los directorios tests de los crates contienen los ensayos de integración.
- README.md y LICENSE documentan el uso y la licencia. docs reúne diseño, alcance, mediciones y plan. benchmarks contiene los registros. .github/workflows/windows.yml define CI con Windows.

## Comprobaciones ejecutadas

En Linux x86_64 pasaron cargo fmt --all -- --check, cargo clippy --workspace --all-targets -- -D warnings, cargo test --workspace y cargo build --workspace --release. Nueve pruebas aprobadas. Una prueba manual de diez minutos quedó sin ejecutar. Se verificaron tasas, captura real, errores, ausencia de datos, plazos independientes, rotación, memoria, exportación, configuración inválida y salida por quit. También se envió SIGINT al monitor con un intervalo de 60 segundos y se obtuvo salida 0 con resumen tras la primera muestra.

En x86_64-pc-windows-gnu se completaron Clippy con advertencias como errores, build release y cargo test --workspace --target x86_64-pc-windows-gnu --no-run mediante MinGW. Se comprobó el formato PE32+ x86-64 del binario. No se ejecutaron los binarios Windows ni el workflow remoto. El artefacto experimental no está firmado.

## Siguiente revisión

Ejecutar el workflow en Windows y el ensayo manual. Verificar PDH en español, permisos restringidos, suspensión y reanudación, cambio de interfaces y procesos de corta duración. Revisar los campos ausentes y datos sensibles antes de compartir cualquier exportación. Contrastar HDD y SSD con el protocolo de PERFORMANCE.md. Registrar aquí versiones, hardware y resultados. No iniciar otros motores sin autorización.
