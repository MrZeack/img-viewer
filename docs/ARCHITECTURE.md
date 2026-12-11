# Arquitectura

**Leer cuando:** se modifique la carga de imágenes, la caché, las miniaturas, la calificación o los hilos de fondo.

## Objetivo

Visor y clasificador de fotos de escritorio (egui/eframe) que navega carpetas de JPEG, HEIF y RAW de cámara sin bloquear la interfaz. La interfaz está en español.

## Módulos

| Ruta | Responsabilidad |
|---|---|
| `src/main.rs` | CLI (`img [CARPETA\|IMAGEN]`, `--help`, `--version`) y arranque |
| `src/app/` | Estado, interfaz, entrada, cuadrícula, histograma, tags, orden, escaneo de carpeta en segundo plano |
| `src/image_loader.rs` | Pool de hilos con cola priorizada que decodifica imágenes |
| `src/cr3.rs`, `src/raf.rs` | Localizan el JPEG embebido de CR3 y RAF |
| `src/metadata_simple.rs`, `src/metadata_loader.rs` | EXIF y metadatos de contenedor en una pasada, en hilo propio |
| `src/thumbnails/` | Generación, índice en disco (`IVTHUMB2`) y cola de miniaturas |
| `src/scoring/` | Calificación 1-10: NIMA (`nima.rs`) y métricas técnicas (`technical.rs`) |
| `src/cache.rs` | LRU genérica con presupuesto de memoria en bytes |
| `src/focus.rs`, `src/composition.rs` | Focus peaking y guías de composición |
| `src/config.rs` | `config.toml`: ver [CONFIGURATION](CONFIGURATION.md) |

## Carga de imágenes

- Cola del pool: `Current` LIFO tiene prioridad sobre `Preload` FIFO (máximo 16). Al cambiar de posición se cancelan las precargas pendientes.
- La caché guarda `CachedImage { image, target_dim }` y nunca reemplaza una entrada por otra de menor resolución.
- Calidad (`H`): normal usa `performance.max_cached_dimension`; alta, el triple con tope de 6144 px; original, sin límite. Al navegar vuelve a normal.
- Al destruir `ImageLoader`, `MetadataLoader` o `ThumbnailService`, la señal de parada se publica con el mutex de la cola tomado; sin él, un hilo puede perder la notificación y colgar el cierre.

| Formato | Decodificación |
|---|---|
| JPEG | Escalado DCT al tamaño objetivo |
| ARW | Demosaico lineal del sensor con quickraw (sin curva de la cámara); si el modelo no está soportado, el JPEG embebido más grande |
| CR3, RAF | JPEG embebido; RAF lo lee desde la cabecera sin cargar los datos del sensor |
| HIF, HEIC | libheif; en Linux requiere el plugin libde265 (ver README) |
| PNG, TIFF, WebP, BMP | crate `image` |

- quickraw entra en pánico con archivos truncados o no soportados: toda llamada va en `catch_unwind` y el perfil release usa `panic = "unwind"`.
- El escáner de JPEG embebido prefiere candidatos con estructura válida (SOI, segmentos, SOS) sobre marcadores sueltos.

## Miniaturas y calificación

- Miniaturas de 384 px en la caché del usuario (`<cache>/thumbs/<hash de la carpeta>`); se generan primero las visibles y se regeneran si el archivo cambia.
- La calificación guarda sus componentes en el índice; la nota final se recalcula al leer (`rescore_with`), por lo que cambiar los pesos no regenera nada.
- NIMA MobileNet (AVA) en ONNX va embebido en el binario y se ejecuta con `tract-onnx`.

## Focus peaking

Laplaciano sobre suavizado gaussiano 3×3 (LoG), paralelo con rayon, umbral 30 sobre `|L|`. La textura resultante se cachea por imagen.

## Decisiones

- 2026-11-23 · Precargas comparten el pool de `ImageLoader` con prioridad menor: evita competir con la imagen actual.
- 2026-11-23 · L/W/D y mover por tag omiten archivos que ya existen en el destino y apilan el movimiento en `undo_stack`: nunca sobrescriben.
- 2026-11-23 · La estética nunca queda bajo el 50 % tras normalizar los pesos de `config.toml`, a pedido del usuario.
- 2026-11-19 · ARW desde datos del sensor: el JPEG embebido del a6000 mide solo 1616 px.
- 2026-11-18 · Nota = 70 % estética, 15 % nitidez, 15 % exposición: con 309 ARW reales, pesos estéticos de 0,5 a 0,8 separan `best/` igual (AUC 0,66-0,67) y 0,7 da la mejor dispersión.

## Riesgos

- NIMA refleja el gusto genérico de AVA y la exposición penaliza fotos low-key; se mitiga con los pesos de `[scoring]`.
- HIF con miniatura embebida inválida tarda ~0,45 s por archivo.
