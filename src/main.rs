use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::OnceLock,
};

use anyhow::{bail, Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};

// Iconos de Nerd Font (Font Awesome), disponibles en JetBrainsMono Nerd Font.
const ICO_LISTA: &str = "\u{f0ca}";
const ICO_HECHO: &str = "\u{f00c}";
const ICO_ANADIR: &str = "\u{f067}";
const ICO_BORRAR: &str = "\u{f1f8}";
const ICO_PENDIENTE: &str = "\u{f096}";
const ICO_HECHA: &str = "\u{f046}";
const ICO_DESHACER: &str = "\u{f0e2}";
const ICO_EDITAR: &str = "\u{f044}";
const ICO_OJO: &str = "\u{f06e}";
const ICO_VOLVER: &str = "\u{f112}";

/// Sangría mínima entre el borde de la ventana y el icono.
const SANGRIA: &str = "";

/// Margen entre la ventana de rofi y el borde de la pantalla.
const MARGEN_PANTALLA: i64 = 24;

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
struct Tarea {
    #[serde(default)]
    nombre: String,
    #[serde(default)]
    descripcion: String,
    #[serde(default)]
    creada: String,
    #[serde(default)]
    completada: String,
    #[serde(default)]
    done: bool,
}

fn ahora() -> String {
    Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn home() -> PathBuf {
    PathBuf::from(env::var("HOME").unwrap_or_else(|_| ".".to_string()))
}

fn data_file() -> PathBuf {
    if let Ok(p) = env::var("ROFI_TASKS_DATA") {
        return PathBuf::from(p);
    }
    home().join(".local/share/rofi-tasks/tareas.json")
}

fn legacy_file() -> PathBuf {
    home().join(".apuntador_tareas/tareas.json")
}

fn cargar_desde(path: &Path) -> Vec<Tarea> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn cargar() -> Vec<Tarea> {
    if env::var("ROFI_TASKS_DATA").is_ok() {
        return cargar_desde(&data_file());
    }
    let nuevo = data_file();
    if nuevo.is_file() {
        return cargar_desde(&nuevo);
    }
    cargar_desde(&legacy_file())
}

fn guardar(tareas: &[Tarea]) -> Result<()> {
    let path = data_file();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).with_context(|| format!("creando {}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(tareas)? + "\n";
    fs::write(&tmp, json).with_context(|| format!("escribiendo {}", tmp.display()))?;
    fs::rename(&tmp, &path).with_context(|| format!("renombrando a {}", path.display()))?;
    Ok(())
}

fn una_linea(texto: &str) -> String {
    texto.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escapar_markup(texto: &str) -> String {
    texto
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn linea_tarea(t: &Tarea) -> String {
    let marca = if t.done { ICO_HECHA } else { ICO_PENDIENTE };
    let mut linea = format!("{marca}  {}", una_linea(&t.nombre));
    let desc = una_linea(&t.descripcion);
    if !desc.is_empty() {
        linea.push_str("  ·  ");
        linea.push_str(&desc);
    }
    linea
}

fn resumen(tareas: &[Tarea]) -> String {
    let pendientes = tareas.iter().filter(|t| !t.done).count();
    let hechas = tareas.len() - pendientes;
    format!("Pendientes: {pendientes} · Hechas: {hechas}")
}

fn rofi_bin() -> String {
    env::var("ROFI").unwrap_or_else(|_| "rofi".to_string())
}

fn ancho_pantalla() -> u32 {
    static ANCHO: OnceLock<u32> = OnceLock::new();
    *ANCHO.get_or_init(|| {
        if let Ok(v) = env::var("ROFI_TASKS_SCREEN_WIDTH") {
            if let Ok(n) = v.parse::<u32>() {
                return n;
            }
        }
        if let Ok(salida) = Command::new("xdpyinfo").output() {
            let texto = String::from_utf8_lossy(&salida.stdout);
            for linea in texto.lines() {
                if let Some(resto) = linea.trim().strip_prefix("dimensions:") {
                    if let Some(ancho) = resto.trim().split('x').next() {
                        if let Ok(n) = ancho.parse::<u32>() {
                            return n;
                        }
                    }
                }
            }
        }
        1366
    })
}

fn offset_derecha(ancho_pantalla: u32, ancho_ventana: u32) -> i64 {
    (ancho_pantalla.saturating_sub(ancho_ventana) as i64 / 2 - MARGEN_PANTALLA).max(0)
}

fn ancho_contenido(lineas: &[String], mesg: &str, buscar: bool) -> u32 {
    const CHAR_PX: usize = 10;
    const PADDING: usize = 50;
    const MAX: u32 = 500;
    let min = if buscar { 340 } else { 280 };

    let max_chars = lineas
        .iter()
        .map(String::as_str)
        .chain(mesg.lines())
        .map(|l| l.chars().count())
        .max()
        .unwrap_or(0);
    ((max_chars * CHAR_PX + PADDING) as u32).clamp(min, MAX)
}

fn tema_menu(buscar: bool, ancho: u32) -> String {
    let offset = offset_derecha(ancho_pantalla(), ancho);
    let mut tema = format!(
        r#"window {{ location: "east"; anchor: "east"; width: {ancho}px; x-offset: {offset}px; padding: 0px; }} mainbox {{ padding: 0px; }} listview {{ padding: 0px; border: 0px; }} element {{ padding: 4px 0px; margin: 0px; }} message {{ border: 0px; }}"#
    );
    if !buscar {
        tema.push_str(" inputbar { enabled: false; }");
    }
    tema
}

fn lanzar_rofi(
    args: &[&str],
    entrada: &[String],
    initial: Option<&str>,
    buscar: bool,
    ancho: u32,
) -> Result<Option<String>> {
    let mut cmd = Command::new(rofi_bin());
    cmd.args(args);
    cmd.arg("-theme-str").arg(tema_menu(buscar, ancho));
    if let Some(filtro) = initial {
        cmd.args(["-filter", filtro]);
    }
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    let mut child = cmd.spawn().context("no se pudo lanzar rofi")?;
    if let Some(mut stdin) = child.stdin.take() {
        for linea in entrada {
            writeln!(stdin, "{linea}")?;
        }
    }
    let salida = child.wait_with_output()?;
    if !salida.status.success() {
        return Ok(None);
    }
    Ok(Some(
        String::from_utf8_lossy(&salida.stdout)
            .trim_end()
            .to_string(),
    ))
}

fn rofi_menu(lineas: &[String], prompt: &str, mesg: &str, buscar: bool) -> Result<Option<usize>> {
    if lineas.is_empty() {
        return Ok(None);
    }
    let lineas: Vec<String> = lineas.iter().map(|l| format!("{SANGRIA}{l}")).collect();
    let mut args = vec!["-dmenu", "-i", "-no-custom", "-format", "i", "-p", prompt];
    if !mesg.is_empty() {
        args.extend(["-mesg", mesg]);
    }
    let Some(salida) = lanzar_rofi(
        &args,
        &lineas,
        None,
        buscar,
        ancho_contenido(&lineas, mesg, buscar),
    )?
    else {
        return Ok(None);
    };
    Ok(salida.trim().parse::<usize>().ok())
}

fn rofi_input(prompt: &str, mesg: &str, initial: &str) -> Result<Option<String>> {
    let mut args = vec!["-dmenu", "-i", "-p", prompt];
    if !mesg.is_empty() {
        args.extend(["-mesg", mesg]);
    }
    let initial = if initial.is_empty() {
        None
    } else {
        Some(initial)
    };
    let Some(salida) = lanzar_rofi(&args, &[], initial, true, 500)? else {
        return Ok(None);
    };
    let texto = salida.trim().to_string();
    Ok(if texto.is_empty() { None } else { Some(texto) })
}

fn rofi_mensaje(texto: &str) -> Result<()> {
    Command::new(rofi_bin())
        .arg("-e")
        .arg(texto)
        .status()
        .context("no se pudo mostrar el mensaje en rofi")?;
    Ok(())
}

fn nueva_tarea() -> Result<Option<Tarea>> {
    let Some(nombre) = rofi_input("Nueva tarea", "", "")? else {
        return Ok(None);
    };
    let descripcion = rofi_input("Descripción (opcional)", &nombre, "")?.unwrap_or_default();
    Ok(Some(Tarea {
        nombre,
        descripcion,
        creada: ahora(),
        ..Tarea::default()
    }))
}

fn alternar(tareas: &mut [Tarea], idx: usize) {
    let t = &mut tareas[idx];
    t.done = !t.done;
    t.completada = if t.done { ahora() } else { String::new() };
}

fn detalle(t: &Tarea) -> String {
    let estado = if t.done { "Completada" } else { "Pendiente" };
    format!(
        "Descripción: {}\nCreada: {}\nCompletada: {}\nEstado: {}",
        if t.descripcion.is_empty() {
            "—"
        } else {
            &t.descripcion
        },
        if t.creada.is_empty() {
            "—"
        } else {
            &t.creada
        },
        if t.completada.is_empty() {
            "—"
        } else {
            &t.completada
        },
        estado
    )
}

fn accion_menu(tareas: &mut Vec<Tarea>, idx: usize) -> Result<bool> {
    let t = tareas[idx].clone();
    let toggle = if t.done {
        format!("{ICO_DESHACER}  Marcar pendiente")
    } else {
        format!("{ICO_HECHO}  Marcar completada")
    };
    let lineas = vec![
        toggle,
        format!("{ICO_EDITAR}  Editar nombre"),
        format!("{ICO_EDITAR}  Editar descripción"),
        format!("{ICO_OJO}  Ver detalle"),
        format!("{ICO_BORRAR}  Eliminar"),
        format!("{ICO_VOLVER}  Volver"),
    ];
    let Some(opcion) = rofi_menu(&lineas, &t.nombre, &escapar_markup(&detalle(&t)), true)? else {
        return Ok(false);
    };
    match opcion {
        0 => {
            alternar(tareas, idx);
            Ok(true)
        }
        1 => {
            if let Some(nombre) = rofi_input("Editar nombre", &detalle(&t), &t.nombre)? {
                tareas[idx].nombre = nombre;
                Ok(true)
            } else {
                Ok(false)
            }
        }
        2 => {
            if let Some(desc) = rofi_input("Editar descripción", &detalle(&t), &t.descripcion)? {
                tareas[idx].descripcion = desc;
                Ok(true)
            } else {
                Ok(false)
            }
        }
        3 => {
            rofi_mensaje(&escapar_markup(&detalle(&t)))?;
            Ok(false)
        }
        4 => {
            let confirmar = vec!["🗑  Sí, eliminar".to_string(), "↩  Cancelar".to_string()];
            if rofi_menu(
                &confirmar,
                "¿Eliminar tarea?",
                &escapar_markup(&t.nombre),
                false,
            )? == Some(0)
            {
                tareas.remove(idx);
                Ok(true)
            } else {
                Ok(false)
            }
        }
        _ => Ok(false),
    }
}

/// Lista las tareas pendientes o hechas; Enter abre el submenú y Esc vuelve.
fn menu_lista(tareas: &mut Vec<Tarea>, hechas: bool) -> Result<()> {
    loop {
        let indices: Vec<usize> = tareas
            .iter()
            .enumerate()
            .filter(|(_, t)| t.done == hechas)
            .map(|(i, _)| i)
            .collect();

        if indices.is_empty() {
            return rofi_mensaje(if hechas {
                "No hay tareas hechas"
            } else {
                "No hay tareas por hacer"
            });
        }

        let lineas: Vec<String> = indices.iter().map(|&i| linea_tarea(&tareas[i])).collect();
        let prompt = if hechas { "Hechas" } else { "Por hacer" };
        let mesg = if hechas {
            "Enter: volver a pendiente · Esc: volver"
        } else {
            "Enter: marcar como hecha · Esc: volver"
        };

        let Some(opcion) = rofi_menu(&lineas, prompt, mesg, true)? else {
            return Ok(());
        };
        let Some(&idx) = indices.get(opcion) else {
            return Ok(());
        };
        if accion_menu(tareas, idx)? {
            guardar(tareas)?;
        }
    }
}

fn menu_eliminar(tareas: &mut Vec<Tarea>) -> Result<()> {
    loop {
        if tareas.is_empty() {
            return rofi_mensaje("No hay tareas que eliminar");
        }

        let lineas: Vec<String> = tareas.iter().map(linea_tarea).collect();
        let Some(opcion) = rofi_menu(&lineas, "Eliminar tarea", &resumen(tareas), true)? else {
            return Ok(());
        };
        let Some(t) = tareas.get(opcion).cloned() else {
            return Ok(());
        };

        let confirmar = vec![
            format!("{ICO_BORRAR}  Sí, eliminar"),
            format!("{ICO_VOLVER}  Cancelar"),
        ];
        if rofi_menu(
            &confirmar,
            "¿Eliminar tarea?",
            &escapar_markup(&t.nombre),
            false,
        )? == Some(0)
        {
            tareas.remove(opcion);
            guardar(tareas)?;
        }
    }
}

fn menu_principal() -> Result<()> {
    let mut tareas = cargar();

    loop {
        let pendientes = tareas.iter().filter(|t| !t.done).count();
        let hechas = tareas.len() - pendientes;
        let lineas = vec![
            format!("{ICO_LISTA}  Tareas por hacer ({pendientes})"),
            format!("{ICO_HECHO}  Tareas hechas ({hechas})"),
            format!("{ICO_ANADIR}  Añadir tarea"),
            format!("{ICO_BORRAR}  Eliminar tarea"),
        ];

        let Some(opcion) = rofi_menu(&lineas, "Tareas", &resumen(&tareas), false)? else {
            break;
        };
        match opcion {
            0 => menu_lista(&mut tareas, false)?,
            1 => menu_lista(&mut tareas, true)?,
            2 => {
                if let Some(t) = nueva_tarea()? {
                    tareas.push(t);
                    guardar(&tareas)?;
                }
            }
            3 => menu_eliminar(&mut tareas)?,
            _ => {}
        }
    }
    Ok(())
}

fn listar() -> Result<()> {
    for t in cargar() {
        let estado = if t.done { "hecha" } else { "pendiente" };
        println!(
            "[{estado}] {}{}",
            t.nombre,
            if t.descripcion.is_empty() {
                String::new()
            } else {
                format!(" · {}", t.descripcion)
            }
        );
    }
    Ok(())
}

fn ayuda() {
    println!(
        "rofi-tasks {}\n\n\
         Uso:\n  rofi-tasks            abre el menú de tareas en rofi\n  \
         rofi-tasks add        añade una tarea desde rofi\n  \
         rofi-tasks list       lista las tareas en la terminal\n\n\
         Datos: ROFI_TASKS_DATA (por defecto ~/.local/share/rofi-tasks/tareas.json)\n\
         Migración: si no existe, se leen ~/.apuntador_tareas/tareas.json",
        env!("CARGO_PKG_VERSION")
    );
}

fn run() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None => menu_principal(),
        Some("-h" | "--help") => {
            ayuda();
            Ok(())
        }
        Some("list") => listar(),
        Some("add") => {
            let mut tareas = cargar();
            if let Some(t) = nueva_tarea()? {
                tareas.push(t);
                guardar(&tareas)?;
            }
            Ok(())
        }
        Some(otro) => bail!("argumento desconocido: {otro}"),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("rofi-tasks: {e:#}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tarea(nombre: &str, done: bool) -> Tarea {
        Tarea {
            nombre: nombre.to_string(),
            done,
            ..Tarea::default()
        }
    }

    #[test]
    fn calcula_offset_derecha() {
        assert_eq!(offset_derecha(1366, 500), 409);
        assert_eq!(offset_derecha(1920, 500), 686);
        assert_eq!(offset_derecha(400, 500), 0);
    }

    #[test]
    fn ajusta_ancho_al_contenido() {
        assert_eq!(ancho_contenido(&["x".repeat(26)], "", false), 310);
        assert_eq!(ancho_contenido(&["x".repeat(100)], "", false), 500);
        assert_eq!(ancho_contenido(&["x".to_string()], "", false), 280);
        assert_eq!(ancho_contenido(&["x".to_string()], "", true), 340);
        assert_eq!(
            ancho_contenido(&[], "Pendientes: 1 · Hechas: 0", false),
            300
        );
    }

    #[test]
    fn alterna_estado_y_fecha() {
        let mut tareas = vec![tarea("a", false)];
        alternar(&mut tareas, 0);
        assert!(tareas[0].done);
        assert!(!tareas[0].completada.is_empty());
        alternar(&mut tareas, 0);
        assert!(!tareas[0].done);
        assert!(tareas[0].completada.is_empty());
    }

    #[test]
    fn resumen_cuenta_estados() {
        let tareas = vec![tarea("a", false), tarea("b", true), tarea("c", false)];
        assert_eq!(resumen(&tareas), "Pendientes: 2 · Hechas: 1");
    }

    #[test]
    fn detalle_muestra_estado() {
        let t = tarea("revisar", false);
        assert!(detalle(&t).contains("Estado: Pendiente"));
    }

    #[test]
    fn lee_json_legado() {
        let raw = r#"[
            {"nombre":"vieja","descripcion":"d","creada":"2026-08-13 12:21:32","completada":"","done":false}
        ]"#;
        let tareas: Vec<Tarea> = serde_json::from_str(raw).unwrap();
        assert_eq!(tareas.len(), 1);
        assert_eq!(tareas[0].nombre, "vieja");
        assert!(!tareas[0].done);
    }

    #[test]
    fn escribe_y_relee() {
        let dir = env::temp_dir().join(format!("rofi-tasks-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tareas.json");
        let tareas = vec![tarea("una", false), tarea("dos", true)];
        let json = serde_json::to_string_pretty(&tareas).unwrap();
        fs::write(&path, json).unwrap();
        let leidas = cargar_desde(&path);
        assert_eq!(leidas.len(), 2);
        assert!(leidas[1].done);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn linea_muestra_estado_y_descripcion() {
        let t = Tarea {
            nombre: "comprar pan".into(),
            descripcion: "integral".into(),
            ..Tarea::default()
        };
        assert_eq!(
            linea_tarea(&t),
            format!("{ICO_PENDIENTE}  comprar pan  ·  integral")
        );
    }
}
