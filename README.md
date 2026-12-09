# Rofi Tasks

Gestor de pendientes ultraligero para rofi, escrito en Rust.

**Rofi Tasks es la evolución de [tasks](https://github.com/jorgeTTPD/tasks)**: la
misma idea de apuntar tareas, pero en vez de una TUI propia de Textual, la
interfaz es rofi y el binario solo se encarga de los datos y las acciones.

## Qué se rescató de `tasks`

- El modelo de datos y el JSON original: `nombre`, `descripcion`, `creada`,
  `completada`, `done`.
- Tus tareas existentes en `~/.apuntador_tareas/tareas.json` (se migran solas).
- La persistencia automática y las fechas de creación / finalización.
- La separación entre tareas pendientes y hechas, marcar/desmarcar, añadir y
  eliminar.

Lo que ya no hace falta: la TUI completa de Textual y la dependencia de Python.

## Por qué Rust

- Un solo binario, arranque instantáneo.
- Sin dependencias de Python/Textual en tiempo de ejecución.
- La integración con rofi es simple (procesos y stdin/stdout).
- Persistencia atómica del JSON.

## Requisitos

- [rofi](https://github.com/davatorium/rofi)
- Rust (`cargo`) solo para compilar

## Instalación

```sh
git clone https://github.com/jorgeTTPD/rofi-tasks.git
cd rofi-tasks
cargo build --release
install -Dm755 target/release/rofi-tasks ~/.local/bin/rofi-tasks
```

## Uso

```sh
rofi-tasks        # abre el menú en rofi
rofi-tasks add    # añade una tarea directamente
rofi-tasks list   # lista las tareas en la terminal
```

### Atajo Super+T

En `~/.config/sxhkd/sxhkdrc`:

```
# Tareas (rofi)
super + t
    $HOME/.local/bin/rofi-tasks
```

Recarga sxhkd con `pkill -USR1 -x sxhkd`.

### Menú principal

- **📝 Tareas por hacer**: lista de pendientes. `Enter` abre el submenú de la tarea.
- **✅ Tareas hechas**: lista de completadas. `Enter` abre el submenú de la tarea.
- **➕ Añadir tarea**: pide nombre y descripción en dos pasos.
- **🗑 Eliminar tarea**: elige una tarea y confirma el borrado.

El submenú de una tarea tiene: marcar completada/pendiente, editar nombre,
editar descripción, ver detalle, eliminar y volver.

Cada lista se queda abierta para poder marcar o borrar varias seguidas: `Esc`
vuelve al menú principal. La ventana de rofi aparece alineada a la derecha y
centrada verticalmente.

Navegación con rofi: escribe para filtrar, `↑`/`↓` para moverte, `Enter` para
seleccionar y `Esc` para cancelar.

## Datos

- Archivo nuevo: `~/.local/share/rofi-tasks/tareas.json`
- Se puede cambiar con `ROFI_TASKS_DATA=/ruta/a/tareas.json`
- Migración: si el archivo nuevo no existe, se lee
  `~/.apuntador_tareas/tareas.json` y se escribe el nuevo formato en cuanto
  hagas el primer cambio.

## Desarrollo

```sh
cargo test
cargo build --release
```
