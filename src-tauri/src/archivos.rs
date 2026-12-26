//! Archivos (etapa 4 del plan «Life OS en el PC», 10 dic 2026).
//!
//! - Ordenar Descargas una vez al día: lo que tiene más de 2 días se mueve a las carpetas de Windows (Imágenes,
//!   Documentos, Videos, Música); instaladores y comprimidos a Descargas\Instaladores y Descargas\Comprimidos.
//!   Nunca se reemplaza nada (si el nombre existe, «(2)»), nunca se borra y cada movimiento se puede deshacer.
//! - Carpeta «Para Life OS» en el Escritorio: lo que se deja en Documentos, Boletas o Dibujo sube a Life OS y después
//!   pasa a «Subidos».
//! - Soltar un archivo sobre la isla: va al AirDrop de Life OS.
//! - Buscar archivos por NOMBRE (nunca se lee lo que tienen adentro) y abrir uno de los encontrados.
//!
//! La isla (static/mane/actividad.js, servido por Life OS) es la que habla con Life OS; aquí solo se toca el disco,
//! y solo en esas carpetas.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use tauri_plugin_opener::OpenerExt;

use crate::{guardar_ajustes, Estado};

/// Máximo que acepta Life OS por archivo (9,5 MB).
pub const MAX_BYTES: u64 = 9_500_000;
const DIAS_MINIMOS: u64 = 2;
const POR_VUELTA: usize = 200;
const PARA_LIFEOS: &str = "Para Life OS";
const SUBCARPETAS: [(&str, &str); 3] = [("Documentos", "documento"), ("Boletas", "boleta"), ("Dibujo", "dibujo")];
const A_MEDIAS: [&str; 7] = ["crdownload", "part", "partial", "tmp", "download", "opdownload", "!ut"];
/// Lo que nunca se abre directo desde una búsqueda (se muestra en su carpeta).
const EJECUTABLES: [&str; 14] =
    ["exe", "msi", "msix", "bat", "cmd", "ps1", "vbs", "js", "jse", "wsf", "scr", "lnk", "com", "reg"];

fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

fn tipo_de(e: &str) -> Option<&'static str> {
    const IMG: [&str; 15] =
        ["jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "svg", "tif", "tiff", "ico", "avif", "jfif", "psd"];
    const DOC: [&str; 17] = [
        "pdf", "doc", "docx", "xls", "xlsx", "xlsm", "csv", "ppt", "pptx", "txt", "odt", "ods", "odp", "rtf", "md", "epub",
        "pages",
    ];
    const VID: [&str; 9] = ["mp4", "mkv", "mov", "avi", "webm", "wmv", "m4v", "flv", "mpg"];
    const MUS: [&str; 9] = ["mp3", "wav", "flac", "m4a", "ogg", "aac", "opus", "wma", "mid"];
    const INST: [&str; 5] = ["exe", "msi", "msix", "appx", "dmg"];
    const ZIP: [&str; 9] = ["zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "iso"];
    let e = e.trim();
    Some(if IMG.contains(&e) {
        "imagen"
    } else if DOC.contains(&e) {
        "documento"
    } else if VID.contains(&e) {
        "video"
    } else if MUS.contains(&e) {
        "musica"
    } else if INST.contains(&e) {
        "instalador"
    } else if ZIP.contains(&e) {
        "comprimido"
    } else {
        return None;
    })
}

/// Un nombre libre en esa carpeta: «foto.jpg», «foto (2).jpg», «foto (3).jpg»…
fn libre(carpeta: &Path, nombre: &str) -> PathBuf {
    let p = carpeta.join(nombre);
    if !p.exists() {
        return p;
    }
    let path = Path::new(nombre);
    let base = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| nombre.into());
    let e = path.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    for n in 2..1000 {
        let p = carpeta.join(format!("{base} ({n}){e}"));
        if !p.exists() {
            return p;
        }
    }
    carpeta.join(format!("{base} ({}){e}", ahora_ms()))
}

fn ahora_ms() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Mueve un archivo sin borrar nada: rename, y si está en otro disco, copia y después saca el original
/// (solo si la copia quedó del mismo tamaño).
fn mover(de: &Path, a: &Path) -> Result<(), String> {
    if let Some(c) = a.parent() {
        fs::create_dir_all(c).map_err(|e| e.to_string())?;
    }
    if fs::rename(de, a).is_ok() {
        return Ok(());
    }
    let n = fs::copy(de, a).map_err(|e| e.to_string())?;
    if fs::metadata(de).map(|m| m.len()).unwrap_or(u64::MAX) == n {
        fs::remove_file(de).map_err(|e| e.to_string())?;
        Ok(())
    } else {
        let _ = fs::remove_file(a);
        Err("La copia no quedó completa".into())
    }
}

fn nombre_carpeta(p: &Path) -> String {
    p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// Windows muestra las carpetas en español pero en el disco se llaman en inglés.
fn en_espanol(carpeta: &str) -> String {
    let mut partes = carpeta.splitn(2, ['\\', '/']);
    let primera = partes.next().unwrap_or("");
    let resto = partes.next();
    let es = match primera.to_lowercase().as_str() {
        "downloads" => "Descargas",
        "documents" => "Documentos",
        "pictures" => "Imágenes",
        "desktop" => "Escritorio",
        "music" => "Música",
        "videos" | "movies" => "Videos",
        _ => primera,
    };
    match resto {
        Some(r) => format!("{es}\\{r}"),
        None => es.to_string(),
    }
}

// ---------------------------------------------------------------- historial (para deshacer)

#[derive(Serialize, Deserialize, Clone)]
pub struct Movido {
    pub id: u64,
    pub nombre: String,
    pub de: String,
    pub a: String,
    pub cuando: String,
    #[serde(default)]
    pub deshecho: bool,
}

fn ruta_historial(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("movidos.json"))
}

fn leer_historial(app: &AppHandle) -> Vec<Movido> {
    ruta_historial(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn guardar_historial(app: &AppHandle, l: &[Movido]) {
    if let Some(p) = ruta_historial(app) {
        let desde = l.len().saturating_sub(3000);
        if let Some(c) = p.parent() {
            let _ = fs::create_dir_all(c);
        }
        let _ = fs::write(p, serde_json::to_string(&l[desde..]).unwrap_or_default());
    }
}

/// Lo que la isla le manda a Life OS: solo el nombre del archivo y las carpetas (sin la ruta completa).
#[derive(Serialize)]
pub struct MovidoVisto {
    id: u64,
    nombre: String,
    de: String,
    a: String,
    cuando: String,
}

// ---------------------------------------------------------------- ordenar Descargas

/// Ordena Descargas (la isla lo pide una vez al día; `hoy` = «AAAA-MM-DD» del PC). Devuelve lo que movió.
fn ordenar_descargas_bloq(app: AppHandle, hoy: String, forzar: Option<bool>) -> Result<Vec<MovidoVisto>, String> {
    let estado = app.state::<Estado>();
    {
        let a = estado.ajustes.lock().unwrap();
        if !a.ordenar {
            return Err("Ordenar Descargas está desactivado en la bandeja de la app.".into());
        }
        if !forzar.unwrap_or(false) && a.ordenado.as_deref() == Some(hoy.as_str()) {
            return Ok(Vec::new());
        }
    }
    let p = app.path();
    let descargas = p.download_dir().map_err(|e| e.to_string())?;
    let destino = |t: &str| -> Option<PathBuf> {
        match t {
            "imagen" => p.picture_dir().ok(),
            "documento" => p.document_dir().ok(),
            "video" => p.video_dir().ok(),
            "musica" => p.audio_dir().ok(),
            "instalador" => Some(descargas.join("Instaladores")),
            "comprimido" => Some(descargas.join("Comprimidos")),
            _ => None,
        }
    };
    let limite = SystemTime::now() - Duration::from_secs(DIAS_MINIMOS * 86_400);
    let mut historial = leer_historial(&app);
    let mut base_id = ahora_ms() as u64;
    let mut hechos = Vec::new();
    let entradas = fs::read_dir(&descargas).map_err(|e| e.to_string())?;
    for ent in entradas.flatten() {
        if hechos.len() >= POR_VUELTA {
            break;
        }
        let ruta = ent.path();
        let Ok(meta) = fs::symlink_metadata(&ruta) else { continue };
        if !meta.is_file() {
            continue;
        }
        let nombre = nombre_carpeta(&ruta);
        let e = ext(&ruta);
        if nombre.starts_with('.') || nombre.eq_ignore_ascii_case("desktop.ini") || A_MEDIAS.contains(&e.as_str()) {
            continue;
        }
        // Ni lo recién bajado ni lo que se tocó en los últimos 2 días.
        let reciente = |t: std::io::Result<SystemTime>| t.map(|t| t > limite).unwrap_or(true);
        if reciente(meta.modified()) || reciente(meta.created()) {
            continue;
        }
        let Some(t) = tipo_de(&e) else { continue };
        let Some(carpeta) = destino(t) else { continue };
        if carpeta == descargas {
            continue;
        }
        let a = libre(&carpeta, &nombre);
        if mover(&ruta, &a).is_err() {
            continue; // en uso u otro problema: queda donde estaba
        }
        base_id += 1;
        let m = Movido {
            id: base_id,
            nombre: nombre_carpeta(&a),
            de: ruta.to_string_lossy().to_string(),
            a: a.to_string_lossy().to_string(),
            cuando: hoy.clone(),
            deshecho: false,
        };
        hechos.push(MovidoVisto {
            id: m.id,
            nombre: m.nombre.clone(),
            de: "Descargas".into(),
            a: match t {
                "imagen" => "Imágenes",
                "documento" => "Documentos",
                "video" => "Videos",
                "musica" => "Música",
                "instalador" => "Descargas\\Instaladores",
                _ => "Descargas\\Comprimidos",
            }
            .into(),
            cuando: hoy.clone(),
        });
        historial.push(m);
    }
    if !hechos.is_empty() {
        guardar_historial(&app, &historial);
    }
    estado.ajustes.lock().unwrap().ordenado = Some(hoy);
    guardar_ajustes(&app);
    Ok(hechos)
}

/// Devuelve un archivo movido a donde estaba (orden «deshacer_archivo» desde Life OS).
pub fn deshacer(app: &AppHandle, id: &str) -> Result<String, String> {
    let id: u64 = id.trim().parse().map_err(|_| "Movimiento inválido".to_string())?;
    let mut historial = leer_historial(app);
    let Some(m) = historial.iter_mut().find(|m| m.id == id) else {
        return Err("No encuentro ese movimiento en este PC.".into());
    };
    if m.deshecho {
        return Ok(format!("«{}» ya estaba de vuelta.", m.nombre));
    }
    let a = PathBuf::from(&m.a);
    if !a.exists() {
        return Err(format!("«{}» ya no está ahí (lo moviste o lo borraste tú).", m.nombre));
    }
    let de = PathBuf::from(&m.de);
    let carpeta = de.parent().map(Path::to_path_buf).ok_or("Carpeta inválida")?;
    let vuelta = libre(&carpeta, &nombre_carpeta(&de));
    mover(&a, &vuelta)?;
    m.deshecho = true;
    let texto = format!("«{}» volvió a {}", nombre_carpeta(&vuelta), en_espanol(&nombre_carpeta(&carpeta)));
    guardar_historial(app, &historial);
    Ok(texto)
}

// ---------------------------------------------------------------- carpeta «Para Life OS»

fn carpeta_para(app: &AppHandle) -> Option<PathBuf> {
    app.path().desktop_dir().ok().map(|d| d.join(PARA_LIFEOS))
}

#[derive(Serialize)]
pub struct PorSubir {
    ruta: String,
    nombre: String,
    tipo: String,
    bytes: u64,
    grande: bool,
}

/// Lo que espera en «Para Life OS» (crea las carpetas la primera vez). Solo archivos quietos hace 5 s o más.
fn para_lifeos_bloq(app: AppHandle) -> Vec<PorSubir> {
    let Some(base) = carpeta_para(&app) else { return Vec::new() };
    for (sub, _) in SUBCARPETAS {
        let _ = fs::create_dir_all(base.join(sub));
    }
    let _ = fs::create_dir_all(base.join("Subidos"));
    let quieto = SystemTime::now() - Duration::from_secs(5);
    let mut out = Vec::new();
    for (sub, tipo) in SUBCARPETAS {
        let Ok(l) = fs::read_dir(base.join(sub)) else { continue };
        for ent in l.flatten().take(20) {
            let ruta = ent.path();
            let Ok(meta) = fs::symlink_metadata(&ruta) else { continue };
            let nombre = nombre_carpeta(&ruta);
            if !meta.is_file() || nombre.starts_with('.') || nombre.eq_ignore_ascii_case("desktop.ini") || A_MEDIAS.contains(&ext(&ruta).as_str()) {
                continue;
            }
            if meta.modified().map(|t| t > quieto).unwrap_or(true) {
                continue;
            }
            out.push(PorSubir {
                ruta: ruta.to_string_lossy().to_string(),
                nombre,
                tipo: tipo.into(),
                bytes: meta.len(),
                grande: meta.len() > MAX_BYTES,
            });
        }
    }
    out
}

fn dentro_de(ruta: &Path, carpeta: &Path) -> bool {
    match (ruta.canonicalize(), carpeta.canonicalize()) {
        (Ok(r), Ok(c)) => r.starts_with(c),
        _ => false,
    }
}

/// Lee un archivo para subirlo: solo de «Para Life OS» o uno que acabas de soltar sobre la isla.
fn leer_archivo_bloq(app: AppHandle, ruta: String) -> Result<tauri::ipc::Response, String> {
    let p = PathBuf::from(&ruta);
    let soltado = app.state::<Estado>().soltados.lock().unwrap().iter().any(|s| s == &p);
    let permitido = soltado || carpeta_para(&app).map_or(false, |c| dentro_de(&p, &c));
    if !permitido {
        return Err("Ese archivo no se puede leer desde Life OS.".into());
    }
    let meta = fs::metadata(&p).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("No es un archivo.".into());
    }
    if meta.len() > MAX_BYTES {
        return Err(format!("«{}» pesa más de 9,5 MB.", nombre_carpeta(&p)));
    }
    Ok(tauri::ipc::Response::new(fs::read(&p).map_err(|e| e.to_string())?))
}

/// Después de subirlo, el archivo pasa a «Para Life OS\Subidos» (no se borra).
fn archivo_subido_bloq(app: AppHandle, ruta: String) -> Result<String, String> {
    let base = carpeta_para(&app).ok_or("Sin Escritorio")?;
    let p = PathBuf::from(&ruta);
    if !dentro_de(&p, &base) || dentro_de(&p, &base.join("Subidos")) {
        return Err("Ese archivo no es de «Para Life OS».".into());
    }
    let a = libre(&base.join("Subidos"), &nombre_carpeta(&p));
    mover(&p, &a)?;
    Ok(nombre_carpeta(&a))
}

// ---------------------------------------------------------------- soltar sobre la isla

#[derive(Serialize)]
pub struct Soltado {
    ruta: String,
    nombre: String,
    bytes: u64,
}

/// La app recuerda los archivos que soltaste (hasta 10) para que la isla los pueda leer y mandar al AirDrop.
pub fn soltar(app: &AppHandle, rutas: &[PathBuf]) -> Vec<Soltado> {
    let mut out = Vec::new();
    let mut guardados = Vec::new();
    for p in rutas.iter().take(10) {
        let Ok(meta) = fs::metadata(p) else { continue };
        if !meta.is_file() {
            continue;
        }
        guardados.push(p.clone());
        out.push(Soltado { ruta: p.to_string_lossy().to_string(), nombre: nombre_carpeta(p), bytes: meta.len() });
    }
    *app.state::<Estado>().soltados.lock().unwrap() = guardados;
    out
}

// ---------------------------------------------------------------- buscar por nombre

fn sin_tildes(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            '_' | '-' | '.' => ' ',
            c => c,
        })
        .collect()
}

#[derive(Serialize)]
struct Encontrado {
    n: usize,
    nombre: String,
    carpeta: String,
    fecha: String,
    kb: u64,
}

fn fecha_de(t: SystemTime) -> String {
    // Fecha aproximada (UTC) solo para mostrar: días desde 1970 → AAAA-MM-DD.
    let dias = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 86_400).unwrap_or(0) as i64;
    let (mut y, mut d) = (1970i64, dias);
    loop {
        let largo = if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 366 } else { 365 };
        if d < largo {
            break;
        }
        d -= largo;
        y += 1;
    }
    let bis = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let meses = [31, if bis { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut m = 0;
    while m < 12 && d >= meses[m] {
        d -= meses[m];
        m += 1;
    }
    format!("{y:04}-{:02}-{:02}", m + 1, d + 1)
}

/// Busca por nombre en Escritorio, Descargas, Documentos, Imágenes, Videos y Música (hasta 5 niveles). Devuelve
/// los 10 más recientes (JSON) y los recuerda para que «abrir_archivo» solo pueda abrir uno de esos.
pub fn buscar(app: &AppHandle, palabras: &str) -> Result<String, String> {
    let palabras: Vec<String> = sin_tildes(palabras).split_whitespace().filter(|w| w.len() >= 2).map(String::from).take(6).collect();
    if palabras.is_empty() {
        return Err("Dime qué buscar (al menos una palabra).".into());
    }
    let p = app.path();
    let casa = p.home_dir().ok();
    let raices: Vec<PathBuf> =
        [p.desktop_dir(), p.download_dir(), p.document_dir(), p.picture_dir(), p.video_dir(), p.audio_dir()]
            .into_iter()
            .flatten()
            .collect();
    let mut hallados: Vec<(SystemTime, PathBuf, u64)> = Vec::new();
    let mut vistos = 0usize;
    let mut pila: Vec<(PathBuf, u8)> = raices.iter().map(|r| (r.clone(), 0)).collect();
    let mut ya: Vec<PathBuf> = Vec::new();
    while let Some((dir, nivel)) = pila.pop() {
        if ya.contains(&dir) {
            continue;
        }
        ya.push(dir.clone());
        let Ok(l) = fs::read_dir(&dir) else { continue };
        for ent in l.flatten() {
            vistos += 1;
            if vistos > 60_000 {
                break;
            }
            let ruta = ent.path();
            let nombre = nombre_carpeta(&ruta);
            if nombre.starts_with('.') || nombre.starts_with('$') {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&ruta) else { continue };
            if meta.is_dir() {
                let n = nombre.to_lowercase();
                if nivel < 5 && !["node_modules", "appdata", "__pycache__", "venv", "target"].contains(&n.as_str()) {
                    pila.push((ruta, nivel + 1));
                }
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            let n = sin_tildes(&nombre);
            if palabras.iter().all(|w| n.contains(w.as_str())) {
                hallados.push((meta.modified().unwrap_or(UNIX_EPOCH), ruta, meta.len()));
            }
        }
    }
    hallados.sort_by(|a, b| b.0.cmp(&a.0));
    hallados.truncate(10);
    let mut lista = Vec::new();
    let mut rutas = Vec::new();
    for (i, (t, ruta, bytes)) in hallados.into_iter().enumerate() {
        let padre = ruta.parent().map(Path::to_path_buf).unwrap_or_default();
        let carpeta = match &casa {
            Some(c) => padre.strip_prefix(c).map(|r| r.to_string_lossy().to_string()).unwrap_or_else(|_| padre.to_string_lossy().to_string()),
            None => padre.to_string_lossy().to_string(),
        };
        lista.push(Encontrado { n: i + 1, nombre: nombre_carpeta(&ruta), carpeta: en_espanol(&carpeta), fecha: fecha_de(t), kb: bytes.div_ceil(1024) });
        rutas.push(ruta);
    }
    *app.state::<Estado>().encontrados.lock().unwrap() = rutas;
    serde_json::to_string(&lista).map_err(|e| e.to_string())
}

/// Abre (o muestra en su carpeta) el resultado número `n` de la última búsqueda. Los programas y scripts nunca se
/// abren directo: se muestran en su carpeta.
pub fn abrir(app: &AppHandle, n: &str, solo_carpeta: bool) -> Result<String, String> {
    let i: usize = n.trim().parse().map_err(|_| "Número inválido".to_string())?;
    let ruta = app
        .state::<Estado>()
        .encontrados
        .lock()
        .unwrap()
        .get(i.wrapping_sub(1))
        .cloned()
        .ok_or("Ese resultado ya no está (busca de nuevo).")?;
    if !ruta.exists() {
        return Err("Ese archivo ya no está ahí.".into());
    }
    let nombre = nombre_carpeta(&ruta);
    if solo_carpeta || EJECUTABLES.contains(&ext(&ruta).as_str()) {
        app.opener().reveal_item_in_dir(&ruta).map_err(|e| e.to_string())?;
        Ok(format!("Mostré «{nombre}» en su carpeta"))
    } else {
        app.opener().open_path(ruta.to_string_lossy(), None::<&str>).map_err(|e| e.to_string())?;
        Ok(format!("Abrí «{nombre}»"))
    }
}

/// `ordenar_descargas` en su propio hilo: trabajo con archivos que no debe frenar la fila principal de la app (ahí van el sonido
/// de los avisos, mover la isla, etc.).
#[tauri::command]
pub async fn ordenar_descargas(app: AppHandle, hoy: String, forzar: Option<bool>) -> Result<Vec<MovidoVisto>, String> {
    tauri::async_runtime::spawn_blocking(move || ordenar_descargas_bloq(app, hoy, forzar)).await.map_err(|e| e.to_string())?
}

/// `para_lifeos` en su propio hilo: trabajo con archivos que no debe frenar la fila principal de la app (ahí van el sonido
/// de los avisos, mover la isla, etc.).
#[tauri::command]
pub async fn para_lifeos(app: AppHandle) -> Vec<PorSubir> {
    tauri::async_runtime::spawn_blocking(move || para_lifeos_bloq(app)).await.unwrap_or_default()
}

/// `leer_archivo` en su propio hilo: trabajo con archivos que no debe frenar la fila principal de la app (ahí van el sonido
/// de los avisos, mover la isla, etc.).
#[tauri::command]
pub async fn leer_archivo(app: AppHandle, ruta: String) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || leer_archivo_bloq(app, ruta)).await.map_err(|e| e.to_string())?
}

/// `archivo_subido` en su propio hilo: trabajo con archivos que no debe frenar la fila principal de la app (ahí van el sonido
/// de los avisos, mover la isla, etc.).
#[tauri::command]
pub async fn archivo_subido(app: AppHandle, ruta: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || archivo_subido_bloq(app, ruta)).await.map_err(|e| e.to_string())?
}

// ---------------------------------------------------------------- envíos entre el PC y el Mac (25 dic 2026)
//
// Ameth: «manda este archivo al Mac». El equipo que lo tiene lee un resultado de su última búsqueda (nunca otra ruta)
// y la isla lo sube a Life OS en partes; el otro equipo lo baja cuando está despierto y aquí se guarda en Descargas.

/// Máximo para mandar un archivo al otro equipo (Life OS lo recibe en partes de 8 MB; más pesado no le cabe bien).
pub const MAX_ENVIO: u64 = 50_000_000;

#[derive(Serialize)]
pub struct InfoEncontrado {
    nombre: String,
    bytes: u64,
}

fn encontrado(app: &AppHandle, n: u32) -> Result<PathBuf, String> {
    let ruta = app
        .state::<Estado>()
        .encontrados
        .lock()
        .unwrap()
        .get((n as usize).wrapping_sub(1))
        .cloned()
        .ok_or("Ese resultado ya no está (busca de nuevo).")?;
    if !ruta.is_file() {
        return Err("Ese archivo ya no está ahí.".into());
    }
    Ok(ruta)
}

/// Nombre y tamaño del resultado `n` de la última búsqueda.
#[tauri::command]
pub async fn info_encontrado(app: AppHandle, n: u32) -> Result<InfoEncontrado, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = encontrado(&app, n)?;
        let bytes = fs::metadata(&r).map_err(|e| e.to_string())?.len();
        Ok(InfoEncontrado { nombre: nombre_carpeta(&r), bytes })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Los bytes del resultado `n` de la última búsqueda (hasta 50 MB), para mandarlo al otro equipo.
#[tauri::command]
pub async fn leer_encontrado(app: AppHandle, n: u32) -> Result<tauri::ipc::Response, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r = encontrado(&app, n)?;
        let m = fs::metadata(&r).map_err(|e| e.to_string())?;
        if m.len() > MAX_ENVIO {
            return Err(format!("«{}» pesa más de 50 MB.", nombre_carpeta(&r)));
        }
        Ok(tauri::ipc::Response::new(fs::read(&r).map_err(|e| e.to_string())?))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Guarda en Descargas un archivo que llegó del otro equipo. Nunca reemplaza nada («nombre (2)»). Devuelve el nombre
/// con que quedó. El nombre viene en la cabecera «x-nombre» (encodeURIComponent) y los bytes en el cuerpo.
#[tauri::command]
pub async fn guardar_recibido(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(datos) = request.body() else {
        return Err("Faltan los datos del archivo.".into());
    };
    let datos = datos.clone();
    if datos.len() as u64 > MAX_ENVIO {
        return Err("El archivo pesa más de 50 MB.".into());
    }
    let nombre = request.headers().get("x-nombre").and_then(|v| v.to_str().ok()).map(desescapar).unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        let limpio: String =
            nombre.chars().map(|c| if "/\\:*?\"<>|".contains(c) || c.is_control() { '_' } else { c }).collect();
        let limpio: String = limpio.trim().trim_start_matches('.').chars().take(150).collect();
        let limpio = if limpio.is_empty() { "archivo".to_string() } else { limpio };
        let descargas = app.path().download_dir().map_err(|e| e.to_string())?;
        fs::create_dir_all(&descargas).map_err(|e| e.to_string())?;
        let destino = libre(&descargas, &limpio);
        fs::write(&destino, &datos).map_err(|e| e.to_string())?;
        Ok(nombre_carpeta(&destino))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Deshace el encodeURIComponent de la isla.
fn desescapar(t: &str) -> String {
    let b = t.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = t.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
