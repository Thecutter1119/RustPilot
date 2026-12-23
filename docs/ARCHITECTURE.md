# Arquitectura y contratos

```mermaid
flowchart LR
  CLI[rustpilot-cli] --> M[rustpilot-monitor]
  CLI --> P[rustpilot-platform]
  CLI --> C[rustpilot-core]
  M --> C
  P --> C
  P --> S[sysinfo]
  P --> W[windows-rs / PDH]
  F[Fuente simulada de pruebas] --> C
```

* **core** define Hardware, Process, Metrics, Sample, Request, Source y el cálculo de tasas. Serde define la representación de salida.
* **platform** mantiene la topología en caché y los contadores previos. sysinfo cubre las mediciones comunes. windows-rs limita la interoperabilidad a native.rs. Los bloques unsafe documentan vida útil, alineación y propiedad. La consulta PDH libera sus contadores al cerrarse.
* **monitor** recibe cualquier Source y tiempo transcurrido inyectable. Decide qué pedir, calcula estadísticas y retiene entradas serializadas con serde_json. La CLI recibe además la muestra tipada para consumidores futuros.
* **cli** compone las dependencias. Clap valida argumentos, toml y Serde cargan la configuración, ctrlc despierta el hilo principal. No requiere un runtime asíncrono.

## Flujo

```mermaid
sequenceDiagram
  participant U as Terminal
  participant M as Monitor
  participant S as Source
  participant H as Historial
  M->>S: collect(Request)
  S-->>M: Metrics o error
  M->>H: push(Sample)
  H->>H: Expirar y rotar
  M-->>U: Resumen o JSON
  U->>M: history o export
  M->>H: Seleccionar intervalo
  H-->>U: JSON en orden temporal
```

Un único hilo muestrea y espera hasta el próximo plazo. La lectura de consola bloquea en otro hilo, con un canal de una orden y líneas de hasta 1024 bytes. Las órdenes y Ctrl+C despiertan al monitor. No hay cola de capturas pendientes. Si una captura consume su intervalo se registra y se espera otro intervalo desde su término. Un retraso superior a medio intervalo o una captura anterior demasiado larga marca gap y reinicia tasas. La salida y la exportación son síncronas. Una terminal o unidad lenta puede retrasar la captura. Una llamada nativa bloqueante también retrasa el cierre.

Modos idle, normal e intensive de 5, 2 y 1 segundos. Procesos cada 10 s y volúmenes cada 15 s como mínimo, en el siguiente tick elegible. Se retienen hasta cinco procesos por consulta por defecto. El conjunto temporal de procesos visibles y sus identidades se renueva al enumerar. El cambio de modo conserva el historial.

## Datos

- seq crece dentro de una sesión. unix_ms indica hora civil de inicio. elapsed_ms y capture_us usan Instant. Comparar tiempos relativos solo dentro de la misma sesión. La ventana conserva entradas de edad inferior a 300 s. Las consultas incluyen ambos extremos.
- Tasas en bytes/s calculadas por diferencia de contadores acumulados y tiempo real entre observaciones del mismo identificador. Entrada y salida equivalen a recepción y envío en red, lectura y escritura en volumen. Un reinicio de contador produce null. Un volumen puede compartir dispositivo con otros. No sumar vistas lógicas y físicas.
- RAM, capacidad, compromiso y E/S acumulada en bytes. CPU y actividad en porcentaje. CPU de proceso dividida por procesadores lógicos. Identidad por PID y creación Unix en segundos. Una reutilización dentro del mismo segundo podría confundirse. Windows contrasta la creación al abrir el handle de E/S. Las operaciones del proceso pueden incluir red y dispositivos.
- Opción ausente equivale a null. Procesos null significa que no hubo enumeración o falló la muestra. Mapas vacíos pueden reflejar una fuente sin datos o una consulta no programada. Revisar errors. sysinfo no distingue todos los fallos de un cero o de un contador anterior. Se omiten frecuencias cero y pares de contadores de volumen en cero por ambigüedad.
- Windows usa GetPerformanceInfo para compromiso y límite. Las cifras swap de sysinfo en Windows son estimaciones basadas en compromiso sobre RAM física. No equivalen a tráfico de paginación.
- PDH usa PdhAddEnglishCounterW y PhysicalDisk(*) para obtener actividad como complemento del tiempo inactivo, operaciones/s y latencias separadas de lectura y escritura en ms, solo con actividad. Excluye _Total. La primera lectura sirve de referencia. Los errores de consulta y de contador se exponen cuando llegan de la API. ETW se aplaza hasta necesitar trazas de eventos.
- La cola VecDeque reserva metadatos para 300 entradas. Guarda cada muestra como JSON en un bloque de longitud exacta. El límite de 4 MiB incluye los slots y los bytes retenidos. Excluye sobrecarga del asignador, buffers temporales y datos vivos de sysinfo. Se rota por el primer límite alcanzado. Si una sola muestra no cabe, la CLI informa el error y termina. La exportación recorre los bloques sin duplicar el historial entero.

## Extensión

Los consumidores futuros podrán recibir Sample por referencia y correlacionar por sesión, secuencia, tiempo e identidad. Mantener separadas observación, hipótesis, acción autorizada y resultado. Antes de consumir archivos históricos entre versiones, definir versión del esquema y reglas de compatibilidad. Las fuentes sintéticas de tests/session.rs prueban el contrato sin depender de Windows.
