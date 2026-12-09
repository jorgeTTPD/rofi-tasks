use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{bail, Context, Result};
use chrono::Local;
use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Filtro {
    Todas,
    Pendientes,
    Hechas,
}

impl Filtro {
    fn label(self) -> &'static str {
        match self {
            Filtro::Todas => "todas",
            Filtro::Pendientes => "pendientes",
            Filtro::Hechas => "hechas",
        }
    }

    fn next(self) -> Self {
        match self {
            Filtro::Todas => Filtro::Pendientes,
            Filtro::Pendientes => Filtro::Hechas,
            Filtro::Hechas => Filtro::Todas,
        }
    }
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

fn indices_visibles(tareas: &[Tarea], filtro: Filtro) -> Vec<usize> {
    tareas
        .iter()
        .enumerate()
        .filter(|(_, t)| match filtro {
            Filtro::Todas => true,
            Filtro::Pendientes => !t.done,
            Filtro::Hechas => t.done,
        })
        .map(|(i, _)| i)
        .collect()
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
    let marca = if t.done { "☑" } else { "☐" };
    let mut linea = format!("{marca}  {}", una_linea(&t.nombre));
    let desc = una_linea(&t.descripcion);
    if !desc.is_empty() {
        linea.push_str("  ·  ");
        linea.push_str(&desc);
    }
    linea
}

fn resumen(tareas: &[Tarea], filtro: Filtro) -> String {
    let pendientes = tareas.iter().filter(|t| !t.done).count();
    let hechas = tareas.len() - pendientes;
    format!(
        "Pendientes: {pendientes} · Hechas: {hechas} · Filtro: {}",
        filtro.label()
    )
}

fn rofi_bin() -> String {
    env::var("ROFI").unwrap_or_else(|_| "rofi".to_string())
}

fn lanzar_rofi(args: &[&str], entrada: &[String], initial: Option<&str>) -> Result<Option<String>> {
    let mut cmd = Command::new(rofi_bin());
    cmd.args(args);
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

fn rofi_menu(lineas: &[String], prompt: &str, mesg: &str) -> Result<Option<usize>> {
    if lineas.is_empty() {
        return Ok(None);
    }
    let mut args = vec!["-dmenu", "-i", "-no-custom", "-format", "i", "-p", prompt];
    if !mesg.is_empty() {
        args.extend(["-mesg", mesg]);
    }
    let Some(salida) = lanzar_rofi(&args, lineas, None)? else {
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
    let Some(salida) = lanzar_rofi(&args, &[], initial)? else {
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
        "↩  Marcar pendiente"
    } else {
        "✅  Marcar completada"
    };
    let lineas = vec![
        toggle.to_string(),
        "✏  Editar nombre".to_string(),
        "✏  Editar descripción".to_string(),
        "📄  Ver detalle".to_string(),
        "🗑  Eliminar".to_string(),
        "↩  Volver".to_string(),
    ];
    let Some(opcion) = rofi_menu(&lineas, &t.nombre, &escapar_markup(&detalle(&t)))? else {
        return Ok(false);
    };
    match opcion {
        0 => {
            let t = &mut tareas[idx];
            t.done = !t.done;
            t.completada = if t.done { ahora() } else { String::new() };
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
            if rofi_menu(&confirmar, "¿Eliminar tarea?", &escapar_markup(&t.nombre))? == Some(0) {
                tareas.remove(idx);
                Ok(true)
            } else {
                Ok(false)
            }
        }
        _ => Ok(false),
    }
}

fn menu_principal() -> Result<()> {
    let mut tareas = cargar();
    let mut filtro = Filtro::Todas;

    loop {
        let visibles = indices_visibles(&tareas, filtro);
        let hechas = tareas.iter().filter(|t| t.done).count();

        let mut lineas = vec![
            "➕  Añadir tarea".to_string(),
            format!("🧹  Limpiar completadas ({hechas})"),
            format!("🔎  Filtro: {}", filtro.label()),
            "────────────────────────────".to_string(),
        ];
        for &i in &visibles {
            lineas.push(linea_tarea(&tareas[i]));
        }
        if visibles.is_empty() {
            lineas.push("(sin tareas)".to_string());
        }

        let Some(opcion) = rofi_menu(&lineas, "Tareas", &resumen(&tareas, filtro))? else {
            break;
        };
        match opcion {
            0 => {
                if let Some(t) = nueva_tarea()? {
                    tareas.push(t);
                    guardar(&tareas)?;
                }
            }
            1 => {
                if hechas > 0 {
                    tareas.retain(|t| !t.done);
                    guardar(&tareas)?;
                }
            }
            2 => filtro = filtro.next(),
            3 => continue,
            n => {
                if let Some(&idx) = visibles.get(n - 4) {
                    if accion_menu(&mut tareas, idx)? {
                        guardar(&tareas)?;
                    }
                }
            }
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
    fn filtra_por_estado() {
        let tareas = vec![tarea("a", false), tarea("b", true), tarea("c", false)];
        assert_eq!(indices_visibles(&tareas, Filtro::Todas), vec![0, 1, 2]);
        assert_eq!(indices_visibles(&tareas, Filtro::Pendientes), vec![0, 2]);
        assert_eq!(indices_visibles(&tareas, Filtro::Hechas), vec![1]);
    }

    #[test]
    fn cicla_filtros() {
        assert_eq!(Filtro::Todas.next().label(), "pendientes");
        assert_eq!(Filtro::Pendientes.next().label(), "hechas");
        assert_eq!(Filtro::Hechas.next().label(), "todas");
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
        assert_eq!(linea_tarea(&t), "☐  comprar pan  ·  integral");
    }
}
