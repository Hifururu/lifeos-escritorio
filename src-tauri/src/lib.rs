//! Life OS para el escritorio (Windows y Mac).
//!
//! Es solo un marco: el cerebro está en el servidor (vida.hifururu.com). La app agrega lo que una pestaña del
//! navegador no puede: la isla de Mane siempre visible arriba al centro, avisos del sistema con sonido, un atajo de
//! teclado, el ícono en la bandeja y abrirse sola al prender el computador.

use std::{
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use serde::{Deserialize, Serialize};
use tauri::{
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, LogicalSize, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent, Wry,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;

/// Dirección de Life OS. LIFEOS_BASE solo sirve para probar la app contra un servidor de prueba.
fn base() -> String {
    std::env::var("LIFEOS_BASE").unwrap_or_else(|_| "https://vida.hifururu.com".into())
}
/// Atajos que se pueden elegir desde el ícono de la bandeja (en Mac, Ctrl = ⌘ y Alt = ⌥).
const ATAJOS: [(&str, &str); 4] = [
    ("CommandOrControl+Shift+Space", "Ctrl/⌘ + Shift + Espacio"),
    ("Alt+Space", "Alt/⌥ + Espacio"),
    ("CommandOrControl+Alt+L", "Ctrl/⌘ + Alt/⌥ + L"),
    ("CommandOrControl+Shift+M", "Ctrl/⌘ + Shift + M"),
];

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
struct Ajustes {
    atajo: String,
    isla: bool,
    silencio: bool,
    /// Dónde dejaste a Mane (en píxeles de pantalla): centro horizontal y borde de arriba. Sin valor = arriba al centro.
    pos: Option<(i32, i32)>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { atajo: ATAJOS[0].0.into(), isla: true, silencio: false, pos: None }
    }
}

struct Estado {
    ajustes: Mutex<Ajustes>,
    /// Solo se recuerda la posición mientras tú arrastras a Mane (no cuando la app la acomoda sola).
    arrastrando: AtomicBool,
    menu: Mutex<Option<Marcas>>,
}

/// Las casillas del menú de la bandeja, para mantenerlas al día.
struct Marcas {
    isla: CheckMenuItem<Wry>,
    silencio: CheckMenuItem<Wry>,
    atajos: Vec<CheckMenuItem<Wry>>,
    inicio: CheckMenuItem<Wry>,
}

// ---------------------------------------------------------------- ajustes guardados

fn ruta_ajustes(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("ajustes.json"))
}

fn leer_ajustes(app: &AppHandle) -> Ajustes {
    ruta_ajustes(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn guardar_ajustes(app: &AppHandle) {
    let a = app.state::<Estado>().ajustes.lock().unwrap().clone();
    if let Some(p) = ruta_ajustes(app) {
        if let Some(dir) = p.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(p, serde_json::to_string_pretty(&a).unwrap_or_default());
    }
}

// ---------------------------------------------------------------- ventanas

/// La página reconoce la app por «LifeOSApp» (así esconde la burbuja de Mane, que aquí vive en la isla).
fn agente() -> String {
    let so = if cfg!(target_os = "windows") {
        "Windows NT 10.0; Win64; x64"
    } else if cfg!(target_os = "macos") {
        "Macintosh; Intel Mac OS X 10_15_7"
    } else {
        "X11; Linux x86_64"
    };
    format!(
        "Mozilla/5.0 ({so}) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 LifeOSApp/{}",
        env!("CARGO_PKG_VERSION")
    )
}

fn url(ruta: &str) -> Url {
    Url::parse(&format!("{}{ruta}", base())).expect("dirección de Life OS")
}

fn es_de_life_os(u: &Url) -> bool {
    let propio = Url::parse(&base()).ok().and_then(|b| b.host_str().map(String::from));
    u.host_str().map(String::from) == propio || u.scheme() == "tauri" || u.host_str() == Some("tauri.localhost")
}

fn principal(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("principal")
}

fn mostrar_principal(app: &AppHandle, ruta: Option<String>) {
    let Some(w) = principal(app) else { return };
    if let Some(r) = ruta.filter(|r| r.starts_with('/') && !r.starts_with("//")) {
        let _ = w.navigate(url(&r));
    }
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

fn alternar_principal(app: &AppHandle) {
    if let Some(w) = principal(app) {
        let al_frente = w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false);
        if al_frente {
            let _ = w.hide();
        } else {
            mostrar_principal(app, None);
        }
    }
}

fn crear_principal(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let app2 = app.clone();
    let w = WebviewWindowBuilder::new(app, "principal", WebviewUrl::External(url("/")))
        .title("Life OS")
        .inner_size(1280.0, 860.0)
        .min_inner_size(420.0, 520.0)
        .user_agent(&agente())
        .visible(visible)
        // Los enlaces a otras páginas (Hardcover, AniList, el banco…) se abren en tu navegador de siempre.
        .on_navigation(move |u| {
            if es_de_life_os(u) || u.scheme() == "about" || u.scheme() == "data" || u.scheme() == "blob" {
                true
            } else {
                let _ = app2.opener().open_url(u.as_str(), None::<&str>);
                false
            }
        })
        .build()?;
    let w2 = w.clone();
    let app3 = app.clone();
    w.on_window_event(move |ev| match ev {
        // Cerrar la ventana solo la esconde: la app sigue en la bandeja (y Mane en la isla).
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let _ = w2.hide();
            poner_isla(&app3, true);
        }
        // Con Life OS al frente, Mane está adentro (la burbuja) y la isla se esconde; al irte a otro programa, vuelve.
        WindowEvent::Focused(al_frente) => poner_isla(&app3, !al_frente),
        _ => {}
    });
    Ok(())
}

/// Altura desde arriba de la pantalla: en Mac queda bajo la barra de menú.
const ARRIBA: f64 = if cfg!(target_os = "macos") { 34.0 } else { 4.0 };

/// Pone la isla donde la dejaste (en cualquier monitor) o, si no, arriba al centro de la pantalla principal.
/// `ancho` va en puntos de la página; se pasa a píxeles con la escala de la ventana.
fn centrar_isla(w: &WebviewWindow, ancho: f64) {
    w.app_handle().state::<Estado>().arrastrando.store(false, Ordering::SeqCst);
    let escala = w.scale_factor().unwrap_or(1.0);
    let ancho_px = (ancho * escala).round() as i32;
    let guardada = w.app_handle().state::<Estado>().ajustes.lock().unwrap().pos;
    let monitores = w.available_monitors().unwrap_or_default();
    if let Some((cx, arriba)) = guardada {
        let en_pantalla = monitores.iter().any(|m| {
            let (p, t) = (m.position(), m.size());
            cx >= p.x && cx < p.x + t.width as i32 && arriba >= p.y - 20 && arriba < p.y + t.height as i32 - 40
        });
        if en_pantalla {
            let _ = w.set_position(PhysicalPosition::new(cx - ancho_px / 2, arriba));
            return;
        }
    }
    let monitor = w.primary_monitor().ok().flatten().or_else(|| w.current_monitor().ok().flatten());
    if let Some(m) = monitor {
        let (p, t) = (m.position(), m.size());
        let arriba = p.y + (ARRIBA * m.scale_factor()).round() as i32;
        let _ = w.set_position(PhysicalPosition::new(p.x + (t.width as i32 - ancho_px) / 2, arriba));
    }
}

/// Al soltar a Mane (o moverla), se recuerda dónde quedó: el centro de la esfera y el borde de arriba.
fn recordar_isla(w: &WebviewWindow, pos: PhysicalPosition<i32>) {
    if !w.app_handle().state::<Estado>().arrastrando.load(Ordering::SeqCst) {
        return;
    }
    let ancho = w.outer_size().map(|t| t.width as i32).unwrap_or(0);
    let app = w.app_handle().clone();
    let nueva = (pos.x + ancho / 2, pos.y);
    let cambio = {
        let estado = app.state::<Estado>();
        let mut a = estado.ajustes.lock().unwrap();
        let cambio = a.pos != Some(nueva);
        a.pos = Some(nueva);
        cambio
    };
    if cambio {
        guardar_ajustes(&app);
    }
}

/// Muestra u oculta la isla (si está activada en la bandeja). Escondida no habla, para no repetir lo que dice la burbuja.
fn poner_isla(app: &AppHandle, ver: bool) {
    let activada = app.state::<Estado>().ajustes.lock().unwrap().isla;
    if let Some(w) = app.get_webview_window("isla") {
        let ver = ver && activada;
        let _ = w.eval(&format!("window.ManeOculta = {};", !ver));
        let _ = if ver { w.show() } else { w.hide() };
    }
}

fn crear_isla(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, "isla", WebviewUrl::External(url("/mane/isla?modo=esfera")))
        .title("Mane")
        .inner_size(110.0, 110.0)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(visible)
        .user_agent(&agente())
        .build()?;
    centrar_isla(&w, 110.0);
    let w2 = w.clone();
    w.on_window_event(move |ev| {
        if let WindowEvent::Moved(pos) = ev {
            recordar_isla(&w2, *pos);
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- lo que la página le pide a la app

#[tauri::command]
fn abrir_principal(app: AppHandle, ruta: Option<String>) {
    mostrar_principal(&app, ruta);
}

/// Aviso del sistema (con sonido). En concentración el servidor ya solo manda los importantes.
#[tauri::command]
fn avisar(app: AppHandle, estado: tauri::State<Estado>, titulo: String, texto: String, ruta: Option<String>) {
    let _ = ruta;
    if estado.ajustes.lock().unwrap().silencio {
        return;
    }
    let aviso = app.notification().builder().title(titulo).body(texto);
    // Windows ya suena con su sonido de aviso; en Mac hay que pedirlo.
    #[cfg(target_os = "macos")]
    let aviso = aviso.sound("Glass");
    let _ = aviso.show();
}

/// Mantener apretada la esfera y moverla: la ventana se arrastra con el mouse (a cualquier monitor).
#[tauri::command]
fn arrastrar_isla(app: AppHandle) {
    if let Some(w) = app.get_webview_window("isla") {
        app.state::<Estado>().arrastrando.store(true, Ordering::SeqCst);
        let _ = w.start_dragging();
    }
}

/// La isla mide lo que mide la pastilla: así no tapa nada más de la pantalla.
#[tauri::command]
fn ajustar_isla(app: AppHandle, ancho: f64, alto: f64) {
    if let Some(w) = app.get_webview_window("isla") {
        let ancho = ancho.clamp(60.0, 760.0).ceil();
        let alto = alto.clamp(30.0, 1000.0).ceil();
        let _ = w.set_size(LogicalSize::new(ancho, alto));
        centrar_isla(&w, ancho);
    }
}

// ---------------------------------------------------------------- actualizaciones solas

fn aviso(app: &AppHandle, texto: &str) {
    let _ = app.notification().builder().title("Life OS").body(texto).show();
}

/// Busca una versión nueva en GitHub; si hay, la descarga, la instala y reinicia la app.
/// `contar` = avisar también cuando no hay nada nuevo (cuando lo pides desde la bandeja).
async fn actualizar(app: AppHandle, contar: bool) {
    let revisor = match app.updater() {
        Ok(r) => r,
        Err(_) => return,
    };
    match revisor.check().await {
        Ok(Some(nueva)) => {
            aviso(&app, &format!("Instalando la versión {} de Life OS… se reabre sola en un momento.", nueva.version));
            match nueva.download_and_install(|_, _| {}, || {}).await {
                Ok(()) => app.restart(),
                Err(e) => aviso(&app, &format!("No se pudo instalar la actualización: {e}")),
            }
        }
        Ok(None) => {
            if contar {
                aviso(&app, &format!("Ya tienes la última versión ({}).", env!("CARGO_PKG_VERSION")));
            }
        }
        Err(e) => {
            if contar {
                aviso(&app, &format!("No se pudo revisar si hay actualización: {e}"));
            }
        }
    }
}

fn revisar_actualizaciones(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        // Primero espera a que todo esté abierto; después revisa cada 6 horas.
        tokio_sleep(20).await;
        loop {
            actualizar(app.clone(), false).await;
            tokio_sleep(6 * 3600).await;
        }
    });
}

async fn tokio_sleep(segundos: u64) {
    tokio::time::sleep(std::time::Duration::from_secs(segundos)).await;
}

// ---------------------------------------------------------------- bandeja y atajo

fn poner_atajo(app: &AppHandle, atajo: &str) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    if gs.register(atajo).is_err() {
        // Si otro programa ya usa ese atajo, prueba el de siempre.
        let _ = gs.register(ATAJOS[0].0);
    }
}

fn al_menu(app: &AppHandle, id: &str) {
    let estado = app.state::<Estado>();
    match id {
        "abrir" => mostrar_principal(app, None),
        "isla" => {
            let si = {
                let mut a = estado.ajustes.lock().unwrap();
                a.isla = !a.isla;
                a.isla
            };
            let al_frente = principal(app).map(|w| w.is_focused().unwrap_or(false)).unwrap_or(false);
            poner_isla(app, si && !al_frente);
            guardar_ajustes(app);
        }
        "silencio" => {
            let mut a = estado.ajustes.lock().unwrap();
            a.silencio = !a.silencio;
            drop(a);
            guardar_ajustes(app);
        }
        "inicio" => {
            let al = app.autolaunch();
            if al.is_enabled().unwrap_or(false) {
                let _ = al.disable();
            } else {
                let _ = al.enable();
            }
        }
        "salir" => app.exit(0),
        "centro" => {
            estado.ajustes.lock().unwrap().pos = None;
            guardar_ajustes(app);
            if let Some(w) = app.get_webview_window("isla") {
                let escala = w.scale_factor().unwrap_or(1.0);
                let ancho = w.outer_size().map(|t| t.width as f64 / escala).unwrap_or(110.0);
                centrar_isla(&w, ancho);
            }
        }
        "actualizar" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { actualizar(app, true).await });
        }
        "recargar" => {
            for etiqueta in ["isla", "principal"] {
                if let Some(w) = app.get_webview_window(etiqueta) {
                    let _ = w.eval("location.reload()");
                }
            }
        }
        otro if otro.starts_with("atajo") => {
            if let Some((tecla, _)) = otro[5..].parse::<usize>().ok().and_then(|i| ATAJOS.get(i)) {
                estado.ajustes.lock().unwrap().atajo = tecla.to_string();
                poner_atajo(app, tecla);
                guardar_ajustes(app);
            }
        }
        _ => {}
    }
    marcar_menu(app);
}

fn marcar_menu(app: &AppHandle) {
    let estado = app.state::<Estado>();
    let a = estado.ajustes.lock().unwrap().clone();
    let menu = estado.menu.lock().unwrap();
    if let Some(m) = menu.as_ref() {
        let _ = m.isla.set_checked(a.isla);
        let _ = m.silencio.set_checked(a.silencio);
        for (i, c) in m.atajos.iter().enumerate() {
            let _ = c.set_checked(ATAJOS[i].0 == a.atajo);
        }
        let _ = m.inicio.set_checked(app.autolaunch().is_enabled().unwrap_or(false));
    }
}

fn crear_bandeja(app: &AppHandle) -> tauri::Result<()> {
    let a = app.state::<Estado>().ajustes.lock().unwrap().clone();
    let abrir = MenuItemBuilder::with_id("abrir", "Abrir Life OS").build(app)?;
    let isla = CheckMenuItemBuilder::with_id("isla", "Mostrar a Mane arriba").checked(a.isla).build(app)?;
    let silencio = CheckMenuItemBuilder::with_id("silencio", "Silenciar avisos").checked(a.silencio).build(app)?;
    let mut atajos = Vec::new();
    for (i, (tecla, nombre)) in ATAJOS.iter().enumerate() {
        atajos.push(CheckMenuItemBuilder::with_id(format!("atajo{i}"), *nombre).checked(a.atajo == *tecla).build(app)?);
    }
    let mut sub = SubmenuBuilder::new(app, "Atajo para abrir Life OS");
    for c in &atajos {
        sub = sub.item(c);
    }
    let sub = sub.build()?;
    let inicio = CheckMenuItemBuilder::with_id("inicio", "Abrir al prender el computador")
        .checked(app.autolaunch().is_enabled().unwrap_or(false))
        .build(app)?;
    let centro = MenuItemBuilder::with_id("centro", "Volver a Mane al centro").build(app)?;
    let recargar = MenuItemBuilder::with_id("recargar", "Recargar Mane y Life OS").build(app)?;
    let actualizar = MenuItemBuilder::with_id("actualizar", format!("Buscar actualización (v{})", env!("CARGO_PKG_VERSION")))
        .build(app)?;
    let salir = MenuItemBuilder::with_id("salir", "Salir").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&abrir)
        .item(&isla)
        .item(&centro)
        .item(&silencio)
        .separator()
        .item(&sub)
        .item(&inicio)
        .separator()
        .item(&recargar)
        .item(&actualizar)
        .item(&salir)
        .build()?;
    *app.state::<Estado>().menu.lock().unwrap() = Some(Marcas { isla, silencio, atajos, inicio });

    let mut bandeja = TrayIconBuilder::with_id("bandeja")
        .tooltip("Life OS")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| al_menu(app, ev.id().as_ref()))
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                mostrar_principal(tray.app_handle(), None);
            }
        });
    if let Some(icono) = app.default_window_icon() {
        bandeja = bandeja.icon(icono.clone());
    }
    bandeja.build(app)?;
    Ok(())
}

// ---------------------------------------------------------------- arranque

pub fn run() {
    let app = tauri::Builder::default()
        // Si ya está abierta, abrirla otra vez solo trae la ventana al frente.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| mostrar_principal(app, None)))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--oculta"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _atajo, ev| {
                    if ev.state() == ShortcutState::Pressed {
                        alternar_principal(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![abrir_principal, avisar, ajustar_isla, arrastrar_isla])
        .setup(|app| {
            let h = app.handle().clone();
            let ajustes = leer_ajustes(&h);
            app.manage(Estado { ajustes: Mutex::new(ajustes.clone()), arrastrando: AtomicBool::new(false), menu: Mutex::new(None) });
            // Al prender el computador parte escondida: solo Mane arriba y el ícono en la bandeja.
            let oculta = std::env::args().any(|a| a == "--oculta");
            crear_principal(&h, !oculta)?;
            crear_isla(&h, ajustes.isla && oculta)?;
            crear_bandeja(&h)?;
            poner_atajo(&h, &ajustes.atajo);
            revisar_actualizaciones(&h);
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("no se pudo abrir Life OS");

    app.run(|app, ev| {
        // Mac: tocar el ícono del Dock vuelve a mostrar la ventana.
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = ev {
            mostrar_principal(app, None);
        }
        let _ = (app, &ev);
    });
}
