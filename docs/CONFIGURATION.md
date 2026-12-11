# Configuración

**Leer cuando:** se edite `config.toml` a mano o se cambie su esquema en `src/config.rs`.

## Ubicación

- macOS: `~/Library/Application Support/fyi.voza.img-viewer/config.toml`
- Linux: `~/.config/img-viewer/config.toml`
- Windows: `%APPDATA%\voza\img-viewer\config\config.toml`

Si no existe, se crea con los valores por defecto. Se escribe de forma atómica (archivo temporal, `sync` y `rename`).

## Claves

| Clave | Defecto | Límites y efecto |
|---|---|---|
| `version` | `2` | Versión del esquema; no editar |
| `cache.image_capacity` | `50` | Mínimo 1 |
| `cache.metadata_capacity` | `50` | Mínimo 1 |
| `cache.image_max_mb` | `512` | 32 a 16384 MiB de imágenes decodificadas en RAM |
| `performance.loader_threads` | `4` | 1 a 64 |
| `performance.preload_distance` | `2` | Imágenes vecinas precargadas a cada lado |
| `performance.max_cached_dimension` | `2048` | 256 a 16384 px; lado mayor en calidad normal |
| `browsing.sort_order` | `date_asc` | `date_asc`, `date_desc`, `score_desc`, `score_asc`; `sort_newest_first` se ignora |
| `view.show_composition` | `false` | Lo guarda `C` / `Shift+C` |
| `view.composition_type` | `RuleOfThirds` | Lo guardan `C` y `↑ ↓` |
| `view.show_focus_peaking` | `false` | Lo guarda `F` |
| `scoring.aesthetic_weight` | `0.70` | Se normalizan los tres pesos; la estética queda en 50 % o más |
| `scoring.sharpness_weight` | `0.15` | |
| `scoring.exposure_weight` | `0.15` | |
| `tags.names` | vacío | Tecla `1`-`9` → nombre del tag; lo edita `T` |

Los valores fuera de límites se ajustan al cargar; una clave ausente toma su valor por defecto.

## Migración y errores

- Un archivo con versión anterior o claves de otro tipo se migra: conserva cada sección válida, descarta las inválidas y se reescribe con la versión actual.
- Un archivo que no es TOML válido se copia a `config.toml.bak` y se reemplaza por los valores por defecto.

**Comprobación:** `cargo test config` cubre migración, límites y respaldo.
