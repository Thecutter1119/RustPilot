# RustPilot · Fase 1

Monitor local de recursos para Windows 10 y 11 x64. CLI experimental con historial temporal. El binario GNU se compiló desde Linux. Falta comprobar su funcionamiento en Windows. Licencia MIT.

## Inicio en Windows

Para usar el ejecutable basta con abrir una terminal en su carpeta con una cuenta estándar. Para compilar desde el código fuente, usa Rust estable x64 (probado con 1.92.0), Visual Studio Build Tools con desarrollo de escritorio C++ y Windows SDK. Ejecuta desde la raíz del workspace.

```powershell
cargo build --workspace --release --locked
cd target\release
.\rustpilot.exe info
.\rustpilot.exe processes --top 10
.\rustpilot.exe benchmark --duration 60
.\rustpilot.exe monitor --interval 2
```

En la misma terminal mientras corre el monitor escribe una instrucción por línea.

```text
history --seconds 60
mode intensive
interval 2
mode idle
stats
export --format json
quit
```

También se admite el prefijo rustpilot dentro de la sesión. History imprime un arreglo JSON. Export crea rustpilot-history.json en el directorio actual y rechaza sobrescrituras. Puedes añadir un nombre sin espacios después de json. Ctrl+C solicita el cierre al terminar la operación en curso. La sesión desaparece al salir. Una nueva ejecución empieza sin historial.

El monitor usa por defecto el perfil normal. Para obtener muestras completas usa `rustpilot monitor --json` (una línea JSON por registro de hardware, muestra y resumen, sin comandos interactivos). La primera captura calienta los contadores. Un guion o null indica que falta el dato. Processes compara dos capturas separadas por un segundo. Ordena por CPU normalizada y luego por RAM. Info es una captura inicial, sin tasas.

Desde la raíz, para ajustar la configuración copia [default.toml](config/default.toml) y ejecuta `cargo run --release -p rustpilot-cli -- --config config/default.toml monitor`. El archivo predeterminado está integrado en el binario. Los intervalos se expresan en segundos enteros de 1 a 3600. Los perfiles cambian por orden del usuario.

## Privacidad

Sin telemetría, servidores, persistencia automática ni cambios de configuración del sistema. No recopilamos teclas, documentos, títulos, argumentos de procesos ni capturas de pantalla. El monitor lee métricas locales mediante bibliotecas y API nativas. **El JSON de diagnóstico contiene nombres de procesos, PID, interfaces y puntos de montaje.** Revísalo antes de compartirlo. La salida de consola también puede quedar registrada por la terminal. No requiere elevar privilegios. Los procesos protegidos pueden ocultar datos.

## Verificación

```text
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo build --workspace --release
```

Las pruebas de integración viven en cada crate para que Cargo las descubra en este workspace virtual. Consulta [estado](docs/DEVELOPMENT-STATUS.md), [arquitectura](docs/ARCHITECTURE.md), [rendimiento](docs/PERFORMANCE.md), [visión](docs/VISION.md) y [plan](docs/ROADMAP.md).
