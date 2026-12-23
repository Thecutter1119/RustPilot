# Rendimiento observado

Ejecuté dos veces `target/release/rustpilot benchmark --duration 60` en Debian 13 x86_64, kernel 6.18.64, con Rust 1.92.0. El entorno virtual comunicó AMD EPYC 9V74, tres CPU lógicas y 10 452 434 944 bytes de RAM. Modo normal, intervalo de 2 s, top 5 cada 10 s, volúmenes cada 15 s y salida redirigida. Sin calentamiento y con compilaciones concurrentes.

| Medición | [Inicial](../benchmarks/linux-initial.txt) | [Versión entregada](../benchmarks/linux-release.txt) |
|---|---:|---:|
| Duración real en s | 60,000 | 60,003 |
| Muestras | 30 | 30 |
| CPU media del proceso | 0,0223 % | 0,0897 % |
| CPU pico observada | 0,1639 % | 0,3257 % |
| RAM máxima observada en MiB | 2,53 | 2,46 |
| Mayor tiempo de captura en ms | 48,559 | 18,705 |
| Historial en bytes | 40 780 | 42 625 |
| Errores y excesos de plazo | 0 | 0 |

No interpretar la diferencia como una mejora o regresión. La carga del entorno varió. El benchmark usa la misma captura que monitor y omite el lector de consola. La media de CPU pondera por segundos entre capturas válidas, tras la primera. El máximo es el mayor promedio de intervalo. La RAM se obtiene de Process::memory en cada muestra, por lo que se pueden perder picos breves. La duración individual mide la consulta de la fuente, sin serialización ni presentación. El registro final suma errores comunicados por la fuente y excesos de plazo. El historial cuenta bytes serializados más slots reservados.

## Protocolo pendiente en Windows

1. Registrar modelo de CPU, núcleos, RAM, HDD o SSD, compilación de Windows, versión de Rust, perfil de energía y configuración TOML. Usar usuario estándar.
2. Compilar release. Medir una línea base con RustPilot cerrado y luego ejecutar `rustpilot benchmark --duration 660`. Observar desde fuera con el Monitor de rendimiento y seleccionar la instancia por PID. Descartar el primer minuto del registro externo.
3. Registrar cada segundo CPU del proceso dividida por el número de procesadores lógicos, conjunto de trabajo privado, bytes privados y escrituras. Comparar con los valores internos y repetir tres veces. Verificar por separado monitor interactivo y modo idle. Comparar las tendencias de disco, CPU y RAM con contadores de idéntica duración.
4. Ejecutar `cargo test --release -p rustpilot-platform resident_memory_soak -- --ignored`. Esta prueba de unos diez minutos compara el residente del recolector tras un minuto con las observaciones posteriores y falla si crece más de 16 MiB. Complementarla con una sesión de varias horas observando el proceso completo y la rotación del historial.

Las metas de menos de 20 MiB y menos del 0,5 % de CPU media en reposo siguen pendientes de validación. El ensayo sintético de 50 000 muestras comprueba los límites del historial y no detecta por sí solo fugas del SO.
