//! Life OS para el escritorio (Windows y Mac).
//!
//! Es solo un marco: el cerebro está en el servidor (vida.hifururu.com). La app agrega lo que una pestaña del
//! navegador no puede: la isla de Ameth siempre visible arriba al centro, avisos del sistema con sonido, un atajo de
//! teclado, el ícono en la bandeja y abrirse sola al prender el computador.

mod archivos;
mod mac;

use std::{
    collections::BTreeMap,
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
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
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
    /// Dónde dejaste a Ameth (en píxeles de pantalla): centro horizontal y borde de arriba. Sin valor = arriba al centro.
    pos: Option<(i32, i32)>,
    /// La compañera del escritorio (el personaje en Spine): si se muestra y dónde la dejaste (esquina de arriba a la izquierda).
    companera: bool,
    pos_companera: Option<(i32, i32)>,
    /// Carpeta con los archivos del personaje. Sin valor = Documentos/Servidor/Life OS escritorio/companera.
    carpeta_companera: Option<String>,
    /// El proyecto Ameth en Claude (la última dirección que pidió Life OS) y dónde dejaste su ventana:
    /// esquina de arriba a la izquierda y tamaño, en píxeles.
    ameth_url: Option<String>,
    ventana_ameth: Option<(i32, i32, u32, u32)>,
    /// Ancho del panel de Ameth dentro de la ventana de Life OS (en puntos).
    ancho_panel_ameth: u32,
    /// Ponerle a Claude los colores y letras de Life OS en esa ventana.
    piel_ameth: bool,
    /// Anotar en Life OS qué programa usas cada minuto (solo el nombre). Se pausa desde la bandeja.
    actividad: bool,
    /// Dejar que Life OS y Ameth le den órdenes al PC (lista cerrada: modos, abrir, música, dormir…).
    ordenes: bool,
    /// Ordenar Descargas sola una vez al día (etapa 4). Se pausa desde la bandeja.
    ordenar: bool,
    /// Último día (AAAA-MM-DD del PC) en que se ordenó Descargas.
    ordenado: Option<String>,
    /// Dónde dejaste la ventana de Life OS (esquina, tamaño en píxeles) y si estaba maximizada.
    ventana_principal: Option<(i32, i32, u32, u32)>,
    maximizada: bool,
    /// La última página de Life OS que tenías abierta (se abre ahí al volver).
    ultima_pagina: Option<String>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self {
            atajo: ATAJOS[0].0.into(),
            isla: true,
            silencio: false,
            pos: None,
            companera: true,
            pos_companera: None,
            carpeta_companera: None,
            ameth_url: None,
            ventana_ameth: None,
            ancho_panel_ameth: 440,
            piel_ameth: true,
            actividad: true,
            ordenes: true,
            ordenar: true,
            ordenado: None,
            ventana_principal: None,
            maximizada: false,
            ultima_pagina: None,
        }
    }
}

struct Estado {
    ajustes: Mutex<Ajustes>,
    /// Solo se recuerda la posición mientras tú arrastras a Ameth (no cuando la app la acomoda sola).
    arrastrando: AtomicBool,
    menu: Mutex<Option<Marcas>>,
    /// Lo mismo para la compañera.
    arrastrando_companera: AtomicBool,
    /// La parte de la ventana de la compañera que es "ella" (en puntos de la página): fuera de ahí los clics pasan.
    zona: Mutex<(f64, f64, f64, f64)>,
    /// Hay un programa en pantalla completa adelante (un juego, un video): la isla se esconde.
    completa: AtomicBool,
    /// La cámara o el micrófono están en uso (una llamada): los avisos no suenan.
    llamada: AtomicBool,
    /// Modo cine: los avisos tampoco suenan.
    cine: AtomicBool,
    /// Programas que la app vio adelante: nombre del .exe → dónde está. Solo estos se pueden abrir con una orden.
    programas: Mutex<BTreeMap<String, String>>,
    /// Mientras la isla pregunta algo («¿Modo cine?»), se pone arriba al centro de ESE monitor (centro y borde de
    /// arriba, en píxeles), aunque normalmente viva en otro.
    pregunta: Mutex<Option<(i32, i32)>>,
    /// Archivos que soltaste sobre la isla (solo esos se pueden leer para mandarlos al AirDrop).
    soltados: Mutex<Vec<PathBuf>>,
    /// Resultados de la última búsqueda de archivos (solo esos se pueden abrir con una orden).
    encontrados: Mutex<Vec<PathBuf>>,
    /// Para la compañera: las categorías de Actividad (programa .exe → trabajo, juego, dibujo…) que manda Life OS.
    categorias: Mutex<BTreeMap<String, String>>,
    /// Lo último que pasó en Life OS (la frase de Ameth), para que la compañera lo diga en un globo: número, texto, tipo.
    globo: Mutex<(u64, String, String)>,
}

/// Las casillas del menú de la bandeja, para mantenerlas al día.
struct Marcas {
    isla: CheckMenuItem<Wry>,
    silencio: CheckMenuItem<Wry>,
    atajos: Vec<CheckMenuItem<Wry>>,
    inicio: CheckMenuItem<Wry>,
    piel: CheckMenuItem<Wry>,
    actividad: CheckMenuItem<Wry>,
    ordenes: CheckMenuItem<Wry>,
    ordenar: CheckMenuItem<Wry>,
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

/// La página reconoce la app por «LifeOSApp» (así esconde la burbuja de Ameth, que aquí vive en la isla).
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

/// La página de Life OS de la ventana principal. Desde la v0.6 la ventana es una ventana normal con hasta tres
/// páginas adentro (Life OS, la cabecera del panel de Ameth y Claude), así que página y ventana se piden por separado.
fn principal(app: &AppHandle) -> Option<tauri::Webview> {
    app.get_webview("principal")
}

fn ventana_principal(app: &AppHandle) -> Option<tauri::Window> {
    app.get_window("principal")
}

fn mostrar_principal(app: &AppHandle, ruta: Option<String>) {
    let (Some(p), Some(w)) = (principal(app), ventana_principal(app)) else { return };
    if let Some(r) = ruta.filter(|r| r.starts_with('/') && !r.starts_with("//")) {
        let _ = p.navigate(url(&r));
    }
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

/// Mac: la app no tiene ícono en el Dock (vive en la notch y en el ícono de la barra de menú), así «Salir» del Dock no
/// la cierra sin querer. Menú propio: Cmd+W y Cmd+Q solo esconden la ventana de Life OS (la notch sigue); para cerrar la
/// app de verdad está «Salir» en el ícono de la barra de menú. Edición queda para copiar y pegar con el teclado.
fn menu_mac(app: &AppHandle) -> tauri::Result<()> {
    let cerrar = MenuItemBuilder::with_id("esconder_principal", "Cerrar ventana").accelerator("CmdOrCtrl+W").build(app)?;
    let esconder = MenuItemBuilder::with_id("esconder_principal_q", "Esconder Life OS").accelerator("CmdOrCtrl+Q").build(app)?;
    let app_menu = SubmenuBuilder::new(app, "Life OS").item(&cerrar).item(&esconder).build()?;
    let edicion = SubmenuBuilder::new(app, "Edición")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let menu = MenuBuilder::new(app).item(&app_menu).item(&edicion).build()?;
    app.set_menu(menu)?;
    // Solo estos dos: los del ícono de la barra de menú los atiende la bandeja.
    app.on_menu_event(|app, ev| {
        if matches!(ev.id().as_ref(), "esconder_principal" | "esconder_principal_q") {
            if let Some(w) = ventana_principal(app) {
                let _ = w.close(); // no la cierra: CloseRequested la esconde y deja la notch
            }
        }
    });
    Ok(())
}

fn alternar_principal(app: &AppHandle) {
    if let Some(w) = ventana_principal(app) {
        let al_frente = w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false);
        if al_frente {
            let _ = w.hide();
        } else {
            mostrar_principal(app, None);
        }
    }
}

/// La ventana guardada, solo si todavía cae dentro de algún monitor (si desconectaste uno, vuelve al centro).
fn lugar_principal(app: &AppHandle) -> Option<(i32, i32, u32, u32)> {
    let (x, y, ancho, alto) = app.state::<Estado>().ajustes.lock().unwrap().ventana_principal?;
    let monitores = app.available_monitors().ok()?;
    let dentro = monitores.iter().any(|m| {
        let (p, t) = (m.position(), m.size());
        x + 80 > p.x && x < p.x + t.width as i32 - 80 && y >= p.y - 10 && y < p.y + t.height as i32 - 80
    });
    (dentro && ancho >= 420 && alto >= 400).then_some((x, y, ancho, alto))
}

/// Anota dónde quedó la ventana (en memoria; se escribe al esconderla o al irte a otro programa).
fn anotar_lugar_principal(w: &tauri::Window) {
    let app = w.app_handle();
    let maxi = w.is_maximized().unwrap_or(false);
    let estado = app.state::<Estado>();
    let mut a = estado.ajustes.lock().unwrap();
    a.maximizada = maxi;
    if maxi || w.is_minimized().unwrap_or(false) {
        return;
    }
    if let (Ok(p), Ok(t)) = (w.outer_position(), w.inner_size()) {
        a.ventana_principal = Some((p.x, p.y, t.width, t.height));
    }
}

/// Página de inicio al abrir la app: la última que tenías (si es de Life OS y no es la de entrar).
fn pagina_inicial(app: &AppHandle) -> String {
    app.state::<Estado>()
        .ajustes
        .lock()
        .unwrap()
        .ultima_pagina
        .clone()
        .filter(|r| r.starts_with('/') && !r.starts_with("//") && !r.starts_with("/login") && !r.starts_with("/mane"))
        .unwrap_or_else(|| "/".into())
}

/// Ctrl+J (⌘J en Mac) abre o cierra el panel de Ameth mientras la ventana de Life OS está al frente.
const ATAJO_PANEL: &str = "CommandOrControl+J";

fn atajo_panel(app: &AppHandle, activo: bool) {
    let gs = app.global_shortcut();
    if activo {
        let _ = gs.register(ATAJO_PANEL);
    } else {
        let _ = gs.unregister(ATAJO_PANEL);
    }
}

fn alternar_panel(app: &AppHandle) {
    if PANEL_ABIERTO.load(Ordering::SeqCst) {
        cerrar_panel(app);
    } else {
        mostrar_panel(app, None);
    }
}

/// Botones laterales del mouse (atrás / adelante) y Alt+← / Alt+→ en Life OS, como en un navegador.
const NAVEGAR_JS: &str = r#"(function () {
  if (window.__lifeosNavegar) return; window.__lifeosNavegar = true;
  addEventListener('mouseup', function (e) {
    if (e.button === 3) { e.preventDefault(); history.back(); }
    else if (e.button === 4) { e.preventDefault(); history.forward(); }
  }, true);
  addEventListener('keydown', function (e) {
    if (!e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    if (e.key === 'ArrowLeft') { e.preventDefault(); history.back(); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); history.forward(); }
  }, true);
})();"#;

fn crear_principal(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let app2 = app.clone();
    let lugar = lugar_principal(app);
    let mut b = tauri::window::WindowBuilder::new(app, "principal")
        .title("Life OS")
        .inner_size(1280.0, 860.0)
        .min_inner_size(420.0, 520.0)
        .visible(visible);
    if lugar.is_none() {
        b = b.center();
    }
    let w = b.build()?;
    if let Some((x, y, ancho, alto)) = lugar {
        let _ = w.set_size(tauri::PhysicalSize::new(ancho, alto));
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
    if app.state::<Estado>().ajustes.lock().unwrap().maximizada {
        let _ = w.maximize();
    }
    let app4 = app.clone();
    let pagina = tauri::webview::WebviewBuilder::new("principal", WebviewUrl::External(url(&pagina_inicial(app))))
        .user_agent(&agente())
        // Sin esto la app se queda con el arrastre (para recibir archivos) y la página no puede arrastrar nada
        // por dentro (la Mesa): sale el ícono de bloqueado. Así la página recibe todo, archivos incluidos.
        .disable_drag_drop_handler()
        .initialization_script(NAVEGAR_JS)
        // Anota la página en que vas, para abrir ahí la próxima vez.
        .on_page_load(move |_w, carga| {
            if carga.event() != tauri::webview::PageLoadEvent::Finished || !es_de_life_os(carga.url()) {
                return;
            }
            let mut ruta = carga.url().path().to_string();
            if let Some(q) = carga.url().query() {
                ruta = format!("{ruta}?{q}");
            }
            if !ruta.starts_with("/login") && !ruta.starts_with("/mane") && ruta.len() < 300 {
                app4.state::<Estado>().ajustes.lock().unwrap().ultima_pagina = Some(ruta);
            }
        })
        // Los enlaces a otras páginas (Hardcover, AniList, el banco…) se abren en tu navegador de siempre.
        .on_new_window({
            let app5 = app.clone();
            move |u, _| pestana_nueva(&app5, &u)
        })
        .on_navigation(move |u| {
            if es_de_life_os(u) || u.scheme() == "about" || u.scheme() == "data" || u.scheme() == "blob" {
                true
            } else {
                let _ = app2.opener().open_url(u.as_str(), None::<&str>);
                false
            }
        });
    w.add_child(pagina, tauri::LogicalPosition::new(0.0, 0.0), LogicalSize::new(1280.0, 860.0))?;
    ubicar_panel(app);
    let w2 = w.clone();
    let app3 = app.clone();
    w.on_window_event(move |ev| match ev {
        // Cerrar la ventana solo la esconde: la app sigue en la bandeja (y Ameth en la isla).
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            anotar_lugar_principal(&w2);
            guardar_ajustes(&app3);
            let _ = w2.hide();
            atajo_panel(&app3, false);
            poner_isla(&app3, true);
        }
        // Con Life OS al frente, Ameth está adentro (la burbuja) y la isla se esconde; al irte a otro programa, vuelve.
        // Ctrl+J solo vale con la ventana al frente (afuera no le quita el atajo a otros programas).
        WindowEvent::Focused(al_frente) => {
            poner_isla(&app3, !al_frente);
            atajo_panel(&app3, *al_frente);
            if !*al_frente {
                anotar_lugar_principal(&w2);
                guardar_ajustes(&app3);
            }
        }
        WindowEvent::Moved(_) => anotar_lugar_principal(&w2),
        // Life OS llena la ventana (menos el panel de Ameth, si está abierto).
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            ubicar_panel(&app3);
            anotar_lugar_principal(&w2);
        }
        _ => {}
    });
    Ok(())
}

/// Altura desde arriba de la pantalla: en Mac queda bajo la barra de menú.
const ARRIBA: f64 = if cfg!(target_os = "macos") { 34.0 } else { 4.0 };

/// En el Mac la isla es una falsa notch: negra, pegada al borde de arriba al centro de la pantalla principal, encima de
/// la barra de menú, en todos los escritorios. No se arrastra (maqueta del 25 dic 2026).
const NOTCH: bool = cfg!(target_os = "macos");

/// Pone la isla donde la dejaste (en cualquier monitor) o, si no, arriba al centro de la pantalla principal.
/// `ancho` va en puntos de la página; se pasa a píxeles con la escala de la ventana.
fn centrar_isla(w: &WebviewWindow, ancho: f64) {
    w.app_handle().state::<Estado>().arrastrando.store(false, Ordering::SeqCst);
    let escala = w.scale_factor().unwrap_or(1.0);
    let ancho_px = (ancho * escala).round() as i32;
    if NOTCH {
        // Siempre arriba al centro de la pantalla principal (la de la barra de menú), tocando el borde.
        let monitor = w.primary_monitor().ok().flatten().or_else(|| w.current_monitor().ok().flatten());
        if let Some(m) = monitor {
            let (p, t) = (m.position(), m.size());
            let ancho_px = (ancho * m.scale_factor()).round() as i32;
            let _ = w.set_position(PhysicalPosition::new(p.x + (t.width as i32 - ancho_px) / 2, p.y));
        }
        return;
    }
    let pregunta = *w.app_handle().state::<Estado>().pregunta.lock().unwrap();
    if let Some((cx, arriba)) = pregunta {
        let _ = w.set_position(PhysicalPosition::new(cx - ancho_px / 2, arriba));
        return;
    }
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

/// Al soltar a Ameth (o moverla), se recuerda dónde quedó: el centro de la esfera y el borde de arriba.
fn recordar_isla(w: &WebviewWindow, pos: PhysicalPosition<i32>) {
    if NOTCH || !w.app_handle().state::<Estado>().arrastrando.load(Ordering::SeqCst) {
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
    let completa = app.state::<Estado>().completa.load(Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("isla") {
        let ver = ver && activada && !completa;
        let _ = w.eval(&format!("window.ManeOculta = {};", !ver));
        let _ = if ver { w.show() } else { w.hide() };
        if ver {
            nivel_notch(&w);
        }
    }
}

/// Mac: la notch va encima de la barra de menú (nivel de la barra de estado), en todos los escritorios, quieta en
/// Mission Control, fuera de Cmd+` y sin acompañar a los programas en pantalla completa (ahí no se ve).
#[cfg(target_os = "macos")]
fn nivel_notch(w: &WebviewWindow) {
    nivel_notch_con(w, false);
}

/// `sobre_completa`: mientras pregunta «¿Modo cine?» se deja ver encima de un video en pantalla completa.
#[cfg(target_os = "macos")]
fn nivel_notch_con(w: &WebviewWindow, sobre_completa: bool) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    let Ok(puntero) = w.ns_window() else { return };
    let puntero = puntero as usize;
    let _ = w.run_on_main_thread(move || {
        if puntero == 0 {
            return;
        }
        // NSStatusWindowLevel = 25 (la barra de menú es 24).
        // canJoinAllSpaces (1) | stationary (16) | ignoresCycle (64) | fullScreenNone (512).
        // Preguntando: fullScreenAuxiliary (256) en vez de fullScreenNone (512).
        let comportamiento: usize = 1 | 16 | 64 | if sobre_completa { 256 } else { 512 };
        // SAFETY: es el NSWindow de esta ventana (Tauri lo entrega) y se usa en el hilo principal, como pide AppKit.
        unsafe {
            let ventana = &*(puntero as *const AnyObject);
            let _: () = msg_send![ventana, setLevel: 25isize];
            let _: () = msg_send![ventana, setCollectionBehavior: comportamiento];
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn nivel_notch(_w: &WebviewWindow) {}

#[cfg(not(target_os = "macos"))]
fn nivel_notch_con(_w: &WebviewWindow, _sobre_completa: bool) {}

/// Mac: cada 0,1 s mira si el mouse está sobre la notch y se lo cuenta a la página (así crece al pasar el mouse
/// aunque la ventana no esté activa, que en Mac la página no siempre lo nota).
fn vigilar_mouse_notch(app: &AppHandle) {
    if !NOTCH {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut antes = false;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let Some(w) = app.get_webview_window("isla") else { continue };
            if !w.is_visible().unwrap_or(false) {
                antes = false;
                continue;
            }
            let (Ok(c), Ok(p), Ok(t)) = (app.cursor_position(), w.outer_position(), w.outer_size()) else { continue };
            // Un poco más arriba cuenta (el mouse pegado al borde de la pantalla).
            let dentro = c.x >= p.x as f64 && c.x < (p.x + t.width as i32) as f64 && c.y >= p.y as f64 - 4.0
                && c.y < (p.y + t.height as i32) as f64;
            if dentro != antes {
                antes = dentro;
                let _ = w.eval(&format!("window.AmethNotchMouse&&window.AmethNotchMouse({dentro})"));
            }
        }
    });
}

fn crear_isla(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let app2 = app.clone();
    let ruta = if NOTCH { "/mane/isla?modo=esfera&forma=notch" } else { "/mane/isla?modo=esfera" };
    let app6 = app.clone();
    let w = WebviewWindowBuilder::new(app, "isla", WebviewUrl::External(url(ruta)))
        .on_new_window(move |u, _| pestana_nueva(&app6, &u))
        // La isla nunca se va a otra página: un enlace de Life OS se abre en la ventana principal (y uno de afuera, en
        // el navegador). Así un aviso con enlace no la deja «pegada» mostrando otra página.
        .on_navigation(move |u| {
            if matches!(u.scheme(), "about" | "data" | "blob") || (es_de_life_os(u) && u.path().starts_with("/mane/isla")) {
                return true;
            }
            if es_de_life_os(u) {
                let ruta = match u.query() {
                    Some(q) => format!("{}?{}", u.path(), q),
                    None => u.path().to_string(),
                };
                let app3 = app2.clone();
                tauri::async_runtime::spawn(async move { mostrar_principal(&app3, Some(ruta)) });
            } else if matches!(u.scheme(), "http" | "https") {
                let _ = app2.opener().open_url(u.as_str(), None::<&str>);
            }
            false
        })
        .title("Ameth")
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
    nivel_notch(&w);
    let w2 = w.clone();
    let app3 = app.clone();
    w.on_window_event(move |ev| match ev {
        WindowEvent::Moved(pos) => recordar_isla(&w2, *pos),
        // Soltar archivos sobre Ameth: la isla los manda al AirDrop de Life OS (etapa 4).
        WindowEvent::DragDrop(tauri::DragDropEvent::Enter { .. }) => {
            let _ = w2.eval("window.AmethSoltando && window.AmethSoltando(true)");
        }
        WindowEvent::DragDrop(tauri::DragDropEvent::Leave) => {
            let _ = w2.eval("window.AmethSoltando && window.AmethSoltando(false)");
        }
        WindowEvent::DragDrop(tauri::DragDropEvent::Drop { paths, .. }) => {
            let l = archivos::soltar(&app3, paths);
            if let Ok(json) = serde_json::to_string(&l) {
                let _ = w2.eval(&format!("window.AmethSoltando && window.AmethSoltando(false); window.AmethSoltar && window.AmethSoltar({json})"));
            }
        }
        _ => {}
    });
    Ok(())
}

// ---------------------------------------------------------------- hablar con Ameth (el proyecto Ameth en Claude)
//
/// Pestañas nuevas (enlaces con target="_blank" o window.open). Sin este manejo, Windows las descarta en silencio y el
/// enlace «no hace nada». Los inicios de sesión de Google o Apple y la revisión «no eres un robot» siguen en la app
/// (ventana emergente normal); un enlace de Life OS se abre en la ventana principal; todo lo demás, en el navegador.
/// Deja en Life OS (app_reportes, tipo «enlace») qué pasó con un enlace: solo el sitio, no la dirección completa.
fn reportar_enlace(app: &AppHandle, via: &str, u: &Url) {
    let host = u.host_str().unwrap_or("").replace(['"', '\\'], "");
    reportar_a_life_os(app, &format!("JSON.stringify({{tipo:'enlace',via:'{via}',sitio:'{host}'}})"));
}

fn pestana_nueva(app: &AppHandle, u: &Url) -> tauri::webview::NewWindowResponse<tauri::Wry> {
    reportar_enlace(app, "pestana", u);
    let host = u.host_str().unwrap_or("");
    let emergentes = ["accounts.google.com", "appleid.apple.com", "challenges.cloudflare.com"];
    if u.scheme() == "https" && emergentes.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))) {
        return tauri::webview::NewWindowResponse::Allow;
    }
    if es_de_life_os(u) {
        let ruta = match u.query() {
            Some(q) => format!("{}?{}", u.path(), q),
            None => u.path().to_string(),
        };
        let app2 = app.clone();
        tauri::async_runtime::spawn(async move { mostrar_principal(&app2, Some(ruta)) });
    } else if matches!(u.scheme(), "http" | "https" | "mailto") {
        let _ = app.opener().open_url(u.as_str(), None::<&str>);
    }
    tauri::webview::NewWindowResponse::Deny
}

// Una ventana aparte con claude.ai adentro. Cerrarla solo la esconde, así la conversación sigue donde la dejaste.
// La sesión de Claude queda guardada en la app (igual que la de Life OS).

/// Solo direcciones de Claude: la página no puede abrir cualquier sitio en esta ventana.
fn es_de_claude(u: &Url) -> bool {
    let host = u.host_str().unwrap_or("");
    u.scheme() == "https" && ["claude.ai", "claude.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

/// Lo que puede cargarse dentro de la ventana de Ameth (Claude y sus inicios de sesión). Lo demás va al navegador.
fn queda_en_ameth(u: &Url) -> bool {
    let host = u.host_str().unwrap_or("");
    // challenges.cloudflare.com: la revisión «no eres un robot» de Claude; si se mandara afuera, abriría el navegador.
    let propios = ["claude.ai", "claude.com", "anthropic.com", "challenges.cloudflare.com", "accounts.google.com", "appleid.apple.com"];
    matches!(u.scheme(), "about" | "data" | "blob")
        || (u.scheme() == "https" && propios.iter().any(|h| host == *h || host.ends_with(&format!(".{h}"))))
}

fn mostrar_ameth(app: &AppHandle, direccion: Option<String>) {
    let estado = app.state::<Estado>();
    let pedida = direccion.and_then(|d| Url::parse(&d).ok()).filter(es_de_claude);
    if let Some(u) = &pedida {
        let cambio = estado.ajustes.lock().unwrap().ameth_url.as_deref() != Some(u.as_str());
        if cambio {
            estado.ajustes.lock().unwrap().ameth_url = Some(u.to_string());
            guardar_ajustes(app);
        }
    }
    if let Some(w) = app.get_webview_window("ameth") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let guardada = estado.ajustes.lock().unwrap().ameth_url.clone();
    let Some(u) = pedida.or_else(|| guardada.and_then(|d| Url::parse(&d).ok())) else {
        // Todavía no sabe cuál es el proyecto: Life OS lo explica.
        mostrar_principal(app, Some("/conector".into()));
        return;
    };
    if let Err(e) = crear_ameth(app, u) {
        aviso(app, &format!("No se pudo abrir la ventana de Ameth: {e}"));
    }
}

/// Colores, fondo y letras de Life OS encima de claude.ai (solo apariencia).
const PIEL_AMETH: &str = include_str!("../../src/piel-ameth.js");
/// Atrapa los clics en enlaces de afuera del chat de Ameth para que se abran en el navegador (ver el archivo).
const ENLACES_AMETH: &str = include_str!("../../src/enlaces-ameth.js");
/// Revisa si la piel quedó puesta y qué nombres de colores usa Claude (sin leer textos), para ajustarla.
const DIAG_AMETH: &str = include_str!("../../src/diag-ameth.js");
static REPORTES_AMETH: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Manda un reporte a Life OS a través de la ventana principal (la de Claude no puede hablar con Life OS).
fn reportar_a_life_os(app: &AppHandle, json_js: &str) {
    if let Some(p) = principal(app) {
        let _ = p.eval(&format!(
            "try{{fetch('/mane/app-reporte',{{method:'POST',headers:{{'Content-Type':'application/json'}},body:{json_js}}})}}catch(e){{}}"
        ));
    }
}

fn crear_ameth(app: &AppHandle, u: Url) -> tauri::Result<()> {
    let app2 = app.clone();
    let a = app.state::<Estado>().ajustes.lock().unwrap().clone();
    let (lugar, piel) = (a.ventana_ameth, a.piel_ameth);
    // Claude se ve como en Chrome (sin la marca de la app, que es solo para Life OS).
    let agente_claude = agente().split(" LifeOSApp/").next().unwrap_or_default().to_string();
    let mut b = WebviewWindowBuilder::new(app, "ameth", WebviewUrl::External(u))
        .title("Ameth · Life OS")
        .inner_size(480.0, 780.0)
        .min_inner_size(360.0, 480.0)
        .theme(Some(tauri::Theme::Dark))
        .background_color(tauri::window::Color(11, 13, 23, 255))
        .user_agent(&agente_claude)
        .initialization_script(&format!("window.__lifeosPiel = {piel};\n{PIEL_AMETH}\n{ENLACES_AMETH}"))
        .on_new_window({
            let app7 = app.clone();
            move |u, _| pestana_nueva(&app7, &u)
        })
        .on_navigation(move |u| {
            if queda_en_ameth(u) {
                true
            } else if matches!(u.scheme(), "http" | "https") {
                reportar_enlace(&app2, "ventana_ameth", u);
                let _ = app2.opener().open_url(u.as_str(), None::<&str>);
                false
            } else {
                // Enlaces a otros programas (claude://, etc.): no se abren solos; queda anotado para revisarlo.
                let que = serde_json::json!({"tipo": "ameth_nav", "url": format!("{}://{}", u.scheme(), u.host_str().unwrap_or(""))});
                reportar_a_life_os(&app2, &serde_json::to_string(&que.to_string()).unwrap_or_default());
                false
            }
        })
        .on_page_load(|w, carga| {
            if carga.event() != tauri::webview::PageLoadEvent::Finished
                || REPORTES_AMETH.fetch_add(1, Ordering::SeqCst) >= 4
            {
                return;
            }
            tauri::async_runtime::spawn(async move {
                tokio_sleep(6).await;
                let app = w.app_handle().clone();
                let _ = w.eval_with_callback(DIAG_AMETH, move |res| reportar_a_life_os(&app, &res));
            });
        });
    if lugar.is_none() {
        b = b.center();
    }
    let w = b.build()?;
    if let Some((x, y, ancho, alto)) = lugar {
        // Solo si ese lugar sigue dentro de algún monitor (por si desconectaste uno).
        let dentro = w.available_monitors().unwrap_or_default().iter().any(|m| {
            let (p, t) = (m.position(), m.size());
            x + 40 >= p.x && y >= p.y && x + 40 < p.x + t.width as i32 && y + 40 < p.y + t.height as i32
        });
        if dentro {
            let _ = w.set_size(tauri::PhysicalSize::new(ancho.max(300), alto.max(400)));
            let _ = w.set_position(PhysicalPosition::new(x, y));
        } else {
            let _ = w.center();
        }
    }
    let w2 = w.clone();
    let app3 = app.clone();
    w.on_window_event(move |ev| {
        if let WindowEvent::CloseRequested { api, .. } = ev {
            api.prevent_close();
            if let (Ok(p), Ok(t)) = (w2.outer_position(), w2.inner_size()) {
                if !w2.is_minimized().unwrap_or(false) && !w2.is_maximized().unwrap_or(false) {
                    app3.state::<Estado>().ajustes.lock().unwrap().ventana_ameth = Some((p.x, p.y, t.width, t.height));
                    guardar_ajustes(&app3);
                }
            }
            let _ = w2.hide();
        }
    });
    Ok(())
}

// ---------------------------------------------------------------- Ameth como panel dentro de la ventana de Life OS
//
// La ventana principal tiene hasta tres páginas: Life OS a la izquierda y, a la derecha, la cabecera del panel
// (src/panel-ameth.html, título y botones) con Claude debajo. Life OS se achica de verdad, así que se acomoda como en
// una ventana más angosta. Cerrar el panel solo lo esconde: la conversación queda.

const ALTO_CABECERA_PANEL: f64 = 40.0;
const ANCHO_PANEL_MIN: u32 = 320;
const ANCHO_PANEL_MAX: u32 = 900;
static PANEL_ABIERTO: AtomicBool = AtomicBool::new(false);

fn tamano_principal(app: &AppHandle) -> Option<(f64, f64)> {
    let w = ventana_principal(app)?;
    let t = w.inner_size().ok()?.to_logical::<f64>(w.scale_factor().unwrap_or(1.0));
    Some((t.width, t.height))
}

/// Ancho real del panel: el guardado, sin dejar a Life OS con menos de 420 puntos.
fn ancho_panel(app: &AppHandle) -> f64 {
    let guardado = app.state::<Estado>().ajustes.lock().unwrap().ancho_panel_ameth as f64;
    let ventana = tamano_principal(app).map(|t| t.0).unwrap_or(1280.0);
    guardado.min(ventana - 420.0).max(ANCHO_PANEL_MIN as f64)
}

/// Acomoda las páginas de la ventana principal según su tamaño y si el panel está abierto.
fn ubicar_panel(app: &AppHandle) {
    let Some((ancho_v, alto_v)) = tamano_principal(app) else { return };
    let abierto = PANEL_ABIERTO.load(Ordering::SeqCst);
    let ancho = if abierto { ancho_panel(app) } else { 0.0 };
    if let Some(p) = principal(app) {
        let _ = p.set_position(tauri::LogicalPosition::new(0.0, 0.0));
        let _ = p.set_size(LogicalSize::new((ancho_v - ancho).max(200.0), alto_v));
    }
    if !abierto {
        return;
    }
    if let Some(c) = app.get_webview("ameth-cab") {
        let _ = c.set_position(tauri::LogicalPosition::new(ancho_v - ancho, 0.0));
        let _ = c.set_size(LogicalSize::new(ancho, ALTO_CABECERA_PANEL));
    }
    if let Some(c) = app.get_webview("ameth-panel") {
        let _ = c.set_position(tauri::LogicalPosition::new(ancho_v - ancho, ALTO_CABECERA_PANEL));
        let _ = c.set_size(LogicalSize::new(ancho, (alto_v - ALTO_CABECERA_PANEL).max(120.0)));
    }
}

fn estado_panel(app: &AppHandle) -> serde_json::Value {
    serde_json::json!({ "abierto": PANEL_ABIERTO.load(Ordering::SeqCst), "ancho": ancho_panel(app).round() as u32,
                        "min": ANCHO_PANEL_MIN, "max": ANCHO_PANEL_MAX })
}

fn cerrar_panel(app: &AppHandle) {
    PANEL_ABIERTO.store(false, Ordering::SeqCst);
    for etiqueta in ["ameth-cab", "ameth-panel"] {
        if let Some(p) = app.get_webview(etiqueta) {
            let _ = p.hide();
        }
    }
    ubicar_panel(app);
    if let Some(p) = principal(app) {
        let _ = p.set_focus();
    }
}

fn mostrar_panel(app: &AppHandle, direccion: Option<String>) {
    let estado = app.state::<Estado>();
    let pedida = direccion.and_then(|d| Url::parse(&d).ok()).filter(es_de_claude);
    if let Some(u) = &pedida {
        estado.ajustes.lock().unwrap().ameth_url = Some(u.to_string());
        guardar_ajustes(app);
    }
    let Some(w) = ventana_principal(app) else { return };
    if app.get_webview("ameth-panel").is_some() {
        PANEL_ABIERTO.store(true, Ordering::SeqCst);
        ubicar_panel(app);
        for etiqueta in ["ameth-cab", "ameth-panel"] {
            if let Some(p) = app.get_webview(etiqueta) {
                let _ = p.show();
            }
        }
        if let Some(p) = app.get_webview("ameth-panel") {
            let _ = p.set_focus();
        }
        return;
    }
    let guardada = estado.ajustes.lock().unwrap().ameth_url.clone();
    let Some(u) = pedida.or_else(|| guardada.and_then(|d| Url::parse(&d).ok())) else {
        mostrar_principal(app, Some("/conector".into()));
        return;
    };
    let piel = estado.ajustes.lock().unwrap().piel_ameth;
    let agente_claude = agente().split(" LifeOSApp/").next().unwrap_or_default().to_string();
    let app2 = app.clone();
    let claude = tauri::webview::WebviewBuilder::new("ameth-panel", WebviewUrl::External(u))
        .user_agent(&agente_claude)
        .background_color(tauri::window::Color(11, 13, 23, 255))
        .initialization_script(&format!("window.__lifeosPiel = {piel};\n{PIEL_AMETH}\n{ENLACES_AMETH}"))
        .on_new_window({
            let app8 = app.clone();
            move |u, _| pestana_nueva(&app8, &u)
        })
        .on_navigation(move |u| {
            if queda_en_ameth(u) {
                true
            } else {
                if matches!(u.scheme(), "http" | "https") {
                    reportar_enlace(&app2, "panel", u);
                    let _ = app2.opener().open_url(u.as_str(), None::<&str>);
                }
                false
            }
        });
    let cab = tauri::webview::WebviewBuilder::new("ameth-cab", WebviewUrl::App("panel-ameth.html".into()))
        .background_color(tauri::window::Color(14, 6, 34, 255));
    PANEL_ABIERTO.store(true, Ordering::SeqCst);
    let Some((ancho_v, alto_v)) = tamano_principal(app) else { return };
    let ancho = ancho_panel(app);
    let creado = w
        .add_child(cab, tauri::LogicalPosition::new(ancho_v - ancho, 0.0), LogicalSize::new(ancho, ALTO_CABECERA_PANEL))
        .and_then(|_| {
            w.add_child(
                claude,
                tauri::LogicalPosition::new(ancho_v - ancho, ALTO_CABECERA_PANEL),
                LogicalSize::new(ancho, (alto_v - ALTO_CABECERA_PANEL).max(120.0)),
            )
        });
    match creado {
        Ok(p) => {
            ubicar_panel(app);
            let _ = p.set_focus();
        }
        Err(e) => {
            // Si no se puede, queda la ventana flotante de siempre.
            PANEL_ABIERTO.store(false, Ordering::SeqCst);
            if let Some(c) = app.get_webview("ameth-cab") {
                let _ = c.close();
            }
            ubicar_panel(app);
            aviso(app, &format!("No se pudo abrir el panel de Ameth ({e}); se abre en su ventana."));
            mostrar_ameth(app, None);
        }
    }
}

// ---------------------------------------------------------------- la compañera del escritorio (guardada para la Fase 3)
//
// No se abre desde la v0.4.0: Ameth vive en la isla. El código queda para las escenas de la Fase 3.
//
// Un personaje animado en Spine que vive en una ventanita transparente, siempre encima. La página (src/companera.html)
// mira qué programa tienes adelante y cambia de animación. Sus archivos (esqueleto, atlas, imagen y el lector de
// Spine) no van en este repositorio: se leen de una carpeta de tu computador.

#[allow(dead_code)]
const ANCHO_C: f64 = 230.0;
#[allow(dead_code)]
const ALTO_C: f64 = 280.0;
/// Los únicos archivos que la página puede pedir de esa carpeta.
const ARCHIVOS_C: [&str; 4] = ["spine-webgl.js", "personaje.skel", "personaje.atlas", "personaje.png"];

#[allow(dead_code)]
fn carpeta_companera(app: &AppHandle) -> Option<PathBuf> {
    if let Some(c) = app.state::<Estado>().ajustes.lock().unwrap().carpeta_companera.clone() {
        return Some(PathBuf::from(c));
    }
    // Documentos puede estar dentro de OneDrive o no: se prueban los lugares habituales y se usa el primero que exista.
    let sub = |d: PathBuf| d.join("Servidor").join("Life OS escritorio").join("companera");
    let casa = app.path().home_dir().ok();
    let candidatas: Vec<PathBuf> = [
        app.path().app_config_dir().ok().map(|d| d.join("companera")),
        app.path().document_dir().ok().map(sub),
        casa.clone().map(|c| sub(c.join("OneDrive").join("Documentos"))),
        casa.clone().map(|c| sub(c.join("OneDrive").join("Documents"))),
        casa.map(|c| sub(c.join("Documents"))),
    ]
    .into_iter()
    .flatten()
    .collect();
    candidatas.iter().find(|c| c.is_dir()).cloned().or_else(|| candidatas.get(1).cloned())
}

#[allow(dead_code)]
fn crear_companera(app: &AppHandle, visible: bool) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, "companera", WebviewUrl::App("companera.html".into()))
        .title("Compañera")
        .inner_size(ANCHO_C, ALTO_C)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(visible)
        .build()?;
    // Mientras la página no diga dónde está el personaje, los clics pasan de largo.
    let _ = w.set_ignore_cursor_events(true);
    ubicar_companera(&w);
    let w2 = w.clone();
    w.on_window_event(move |ev| {
        if let WindowEvent::Moved(pos) = ev {
            let app = w2.app_handle();
            if app.state::<Estado>().arrastrando_companera.load(Ordering::SeqCst) {
                app.state::<Estado>().ajustes.lock().unwrap().pos_companera = Some((pos.x, pos.y));
                guardar_ajustes(app);
            }
        }
    });
    vigilar_mouse(app);
    Ok(())
}

/// Donde la dejaste o, si no, abajo a la derecha de la pantalla principal (sobre la barra de tareas).
#[allow(dead_code)]
fn ubicar_companera(w: &WebviewWindow) {
    let app = w.app_handle();
    app.state::<Estado>().arrastrando_companera.store(false, Ordering::SeqCst);
    let guardada = app.state::<Estado>().ajustes.lock().unwrap().pos_companera;
    let monitores = w.available_monitors().unwrap_or_default();
    if let Some((x, y)) = guardada {
        let en_pantalla = monitores.iter().any(|m| {
            let (p, t) = (m.position(), m.size());
            x + 40 >= p.x && x < p.x + t.width as i32 - 40 && y >= p.y - 20 && y < p.y + t.height as i32 - 60
        });
        if en_pantalla {
            let _ = w.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    if let Some(m) = w.primary_monitor().ok().flatten() {
        let (p, t, e) = (m.position(), m.size(), m.scale_factor());
        let x = p.x + t.width as i32 - ((ANCHO_C + 24.0) * e).round() as i32;
        let y = p.y + t.height as i32 - ((ALTO_C + 48.0) * e).round() as i32;
        let _ = w.set_position(PhysicalPosition::new(x, y));
    }
}

/// Revisa el mouse 20 veces por segundo: sobre el personaje, la ventana recibe los clics; fuera, pasan al escritorio.
#[allow(dead_code)]
fn vigilar_mouse(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut ignorando = true;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(50));
            let Some(w) = app.get_webview_window("companera") else { break };
            if !w.is_visible().unwrap_or(false) {
                continue;
            }
            let (Ok(cursor), Ok(pos), Ok(escala)) = (w.cursor_position(), w.inner_position(), w.scale_factor()) else {
                continue;
            };
            let (zx, zy, za, zh) = *app.state::<Estado>().zona.lock().unwrap();
            let x = (cursor.x - pos.x as f64) / escala;
            let y = (cursor.y - pos.y as f64) / escala;
            let encima = za > 0.0 && x >= zx && x <= zx + za && y >= zy && y <= zy + zh;
            if encima == ignorando {
                ignorando = !encima;
                let _ = w.set_ignore_cursor_events(ignorando);
            }
        }
    });
}

#[allow(dead_code)]
fn poner_companera(app: &AppHandle, ver: bool) {
    if let Some(w) = app.get_webview_window("companera") {
        let _ = if ver { w.show() } else { w.hide() };
    }
}

#[tauri::command]
async fn companera_archivo(app: AppHandle, nombre: String) -> Result<tauri::ipc::Response, String> {
    if !ARCHIVOS_C.contains(&nombre.as_str()) {
        return Err("archivo no permitido".into());
    }
    let carpeta = carpeta_companera(&app).ok_or("sin carpeta")?;
    // leer el archivo en su propio hilo (son pesados) para no frenar la fila principal
    tauri::async_runtime::spawn_blocking(move || {
        fs::read(carpeta.join(&nombre))
            .map(tauri::ipc::Response::new)
            .map_err(|e| format!("{} ({e})", carpeta.join(&nombre).display()))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn zona_companera(app: AppHandle, x: f64, y: f64, ancho: f64, alto: f64) {
    *app.state::<Estado>().zona.lock().unwrap() = (x, y, ancho, alto);
}

#[tauri::command]
fn arrastrar_companera(app: AppHandle) {
    if let Some(w) = app.get_webview_window("companera") {
        app.state::<Estado>().arrastrando_companera.store(true, Ordering::SeqCst);
        let _ = w.start_dragging();
    }
}

/// El programa que tienes adelante: su ejecutable, el título de la ventana y si ocupa toda la pantalla.
#[derive(Serialize)]
struct Activa {
    exe: String,
    titulo: String,
    completa: bool,
    /// Segundos sin tocar el teclado ni el mouse.
    inactivo: u64,
    /// Rectángulo del monitor donde está esa ventana (izquierda, arriba, derecha, abajo; en píxeles de pantalla).
    monitor: (i32, i32, i32, i32),
    /// La cámara o el micrófono los está usando algún programa (lo dice Windows en su registro de privacidad).
    camara: bool,
    microfono: bool,
    /// Si Felipe deja que se anote la actividad (casilla de la bandeja). La isla solo manda el nombre del programa.
    registrar: bool,
    /// Si Felipe deja que Life OS y Ameth le den órdenes al PC (casilla de la bandeja).
    ordenes: bool,
    /// Juegos de la lista JUEGOS que están abiertos (aunque no estén adelante): para saber cuándo se abren y se cierran.
    juegos: Vec<String>,
    /// Espacio del disco principal en GB (0 = no se sabe).
    disco_libre: f64,
    disco_total: f64,
}

/// Juegos que Life OS sigue (recordatorio de diarios al abrir y «¿tiraste algo?» al cerrar).
const JUEGOS: [&str; 3] = ["zenlesszonezero.exe", "starrail.exe", "genshinimpact.exe"];

/// Life OS (la isla) manda las categorías de Actividad, las mismas que editas en Actividad → Categorías.
#[tauri::command]
async fn companera_categorias(app: AppHandle, cats: BTreeMap<String, String>) {
    let limpias = cats
        .into_iter()
        .filter(|(k, v)| k.len() < 120 && v.len() < 40)
        .map(|(k, v)| (k.to_lowercase(), v))
        .take(600)
        .collect();
    *app.state::<Estado>().categorias.lock().unwrap() = limpias;
}

/// Algo que pasó en Life OS (un hábito completo, un aviso): la compañera lo dice en un globo.
#[tauri::command]
async fn companera_globo(app: AppHandle, texto: String, tipo: Option<String>) {
    let texto: String = texto.chars().take(160).collect();
    if texto.trim().is_empty() {
        return;
    }
    let tipo: String = tipo.unwrap_or_default().chars().take(40).collect();
    let id = {
        let estado = app.state::<Estado>();
        let mut g = estado.globo.lock().unwrap();
        *g = (g.0 + 1, texto.clone(), tipo.clone());
        g.0
    };
    // Al tiro a la compañera (antes lo veía recién en su próxima revisión, hasta 1,5 s después).
    let _ = app.emit_to("companera", "companera-globo", serde_json::json!({ "id": id, "texto": texto, "tipo": tipo }));
}

/// Lo que la compañera necesita saber cada poco: categorías, el último globo y si estás en una llamada.
#[tauri::command]
fn companera_estado(app: AppHandle) -> serde_json::Value {
    let estado = app.state::<Estado>();
    let g = estado.globo.lock().unwrap().clone();
    serde_json::json!({
        "categorias": *estado.categorias.lock().unwrap(),
        "globo": { "id": g.0, "texto": g.1, "tipo": g.2 },
        "llamada": estado.llamada.load(Ordering::SeqCst),
    })
}

#[tauri::command]
fn ventana_activa() -> Option<Activa> {
    ventana_activa_so()
}

#[cfg(windows)]
fn ventana_activa_so() -> Option<Activa> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, RECT},
        Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
        System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION},
        System::SystemInformation::GetTickCount,
        UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId},
    };
    // SAFETY: llamadas de solo lectura a Windows con búferes propios y tamaños correctos.
    unsafe {
        let h = GetForegroundWindow();
        if h.is_null() {
            return None;
        }
        let mut t = [0u16; 512];
        let n = GetWindowTextW(h, t.as_mut_ptr(), t.len() as i32).max(0) as usize;
        let titulo = String::from_utf16_lossy(&t[..n]);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, &mut pid);
        let mut exe = String::new();
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !p.is_null() {
            let mut b = [0u16; 1024];
            let mut largo = b.len() as u32;
            if QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut largo) != 0 {
                exe = String::from_utf16_lossy(&b[..largo as usize]);
            }
            CloseHandle(p);
        }
        // Juegos con antitrampas (ZZZ, Star Rail…) no dejan leer dónde están: al menos el nombre sale de la lista
        // de procesos.
        if exe.is_empty() && pid != 0 {
            exe = nombre_por_pid(pid);
        }
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        let hay_monitor = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) != 0;
        let m = mi.rcMonitor;
        let monitor = (m.left, m.top, m.right, m.bottom);
        let completa = hay_monitor
            && r.left <= mi.rcMonitor.left
            && r.top <= mi.rcMonitor.top
            && r.right >= mi.rcMonitor.right
            && r.bottom >= mi.rcMonitor.bottom;
        let mut li = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let inactivo = if GetLastInputInfo(&mut li) != 0 { GetTickCount().wrapping_sub(li.dwTime) as u64 / 1000 } else { 0 };
        Some(Activa {
            exe,
            titulo,
            completa,
            inactivo,
            monitor,
            camara: false,
            microfono: false,
            registrar: true,
            ordenes: true,
            juegos: Vec::new(),
            disco_libre: 0.0,
            disco_total: 0.0,
        })
    }
}

/// ¿Algún programa está usando la cámara («webcam») o el micrófono («microphone»)? Windows lo anota en
/// HKCU\...\CapabilityAccessManager\ConsentStore: mientras se usa, «LastUsedTimeStop» vale 0. Solo lectura.
#[cfg(windows)]
fn en_uso(cual: &str) -> bool {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    fn w(t: &str) -> Vec<u16> {
        t.encode_utf16().chain(std::iter::once(0)).collect()
    }
    // SAFETY: lecturas del registro con búferes propios; cada clave abierta se cierra.
    unsafe fn valor(h: HKEY, nombre: &str) -> Option<u64> {
        let mut v: u64 = 0;
        let mut tam = 8u32;
        let n = w(nombre);
        (RegQueryValueExW(h, n.as_ptr(), null(), null_mut(), &mut v as *mut u64 as *mut u8, &mut tam) == 0).then_some(v)
    }
    unsafe fn alguna(h: HKEY) -> bool {
        let mut i = 0u32;
        loop {
            let mut nombre = [0u16; 512];
            let mut largo = nombre.len() as u32;
            if RegEnumKeyExW(h, i, nombre.as_mut_ptr(), &mut largo, null(), null_mut(), null_mut(), null_mut()) != 0 {
                return false;
            }
            i += 1;
            let mut sub: HKEY = null_mut();
            if RegOpenKeyExW(h, nombre.as_ptr(), 0, KEY_READ, &mut sub) != 0 {
                continue;
            }
            let (partio, paro) = (valor(sub, "LastUsedTimeStart"), valor(sub, "LastUsedTimeStop"));
            RegCloseKey(sub);
            if partio.unwrap_or(0) > 0 && paro == Some(0) {
                return true;
            }
        }
    }
    let base = format!("Software\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{cual}");
    unsafe {
        for ruta in [base.clone(), format!("{base}\\NonPackaged")] {
            let mut h: HKEY = null_mut();
            let r = w(&ruta);
            if RegOpenKeyExW(HKEY_CURRENT_USER, r.as_ptr(), 0, KEY_READ, &mut h) == 0 {
                let si = alguna(h);
                RegCloseKey(h);
                if si {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(target_os = "macos")]
fn en_uso(cual: &str) -> bool {
    cual == "microphone" && mac::microfono_en_uso()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn en_uso(_cual: &str) -> bool {
    false
}

/// Cuáles de los JUEGOS están abiertos ahora (mira la lista de procesos; solo los nombres).
fn juegos_abiertos() -> Vec<String> {
    let l: Vec<String> = JUEGOS.iter().map(|j| j.to_string()).collect();
    procesos_abiertos(&l)
}

/// Para el modo juego de las luces: cuáles de estos programas siguen abiertos (aunque estén minimizados o atrás).
/// Así el modo termina al CERRAR el juego, no al dejarlo en segundo plano.
#[tauri::command]
async fn abiertos(nombres: Vec<String>) -> Vec<String> {
    let l: Vec<String> = nombres.iter().take(20).map(|n| n.to_lowercase()).collect();
    // en su propio hilo: mirar la lista de procesos no frena la fila principal de la app
    tauri::async_runtime::spawn_blocking(move || procesos_abiertos(&l)).await.unwrap_or_default()
}

/// Cuáles de estos nombres de .exe están en la lista de procesos (solo los nombres).
#[cfg(windows)]
fn procesos_abiertos(buscados: &[String]) -> Vec<String> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
    };
    let mut out = Vec::new();
    // SAFETY: foto de la lista de procesos con una estructura propia del tamaño correcto; se cierra al final.
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if foto == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut hay = Process32FirstW(foto, &mut e) != 0;
        while hay {
            let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let nombre = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase();
            if buscados.contains(&nombre) && !out.contains(&nombre) {
                out.push(nombre);
            }
            hay = Process32NextW(foto, &mut e) != 0;
        }
        CloseHandle(foto);
    }
    out
}

#[cfg(target_os = "macos")]
fn procesos_abiertos(buscados: &[String]) -> Vec<String> {
    mac::abiertos(buscados)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn procesos_abiertos(_buscados: &[String]) -> Vec<String> {
    Vec::new()
}

/// Nombre del .exe de un proceso por su número (sin ruta), mirando la lista de procesos.
#[cfg(windows)]
fn nombre_por_pid(pid: u32) -> String {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
    };
    // SAFETY: igual que juegos_abiertos.
    unsafe {
        let foto = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if foto == INVALID_HANDLE_VALUE {
            return String::new();
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut hay = Process32FirstW(foto, &mut e) != 0;
        let mut out = String::new();
        while hay {
            if e.th32ProcessID == pid {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                out = String::from_utf16_lossy(&e.szExeFile[..n]);
                break;
            }
            hay = Process32NextW(foto, &mut e) != 0;
        }
        CloseHandle(foto);
        out
    }
}

/// Espacio libre y total del disco principal, en GB.
#[cfg(windows)]
fn disco() -> (f64, f64) {
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    let raiz: Vec<u16> = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()).encode_utf16().chain("\\".encode_utf16()).chain(std::iter::once(0)).collect();
    let (mut libre, mut total, mut _todo) = (0u64, 0u64, 0u64);
    // SAFETY: solo lectura, con variables propias.
    let ok = unsafe { GetDiskFreeSpaceExW(raiz.as_ptr(), &mut libre, &mut total, &mut _todo) } != 0;
    if ok {
        (libre as f64 / 1e9, total as f64 / 1e9)
    } else {
        (0.0, 0.0)
    }
}

#[cfg(target_os = "macos")]
fn disco() -> (f64, f64) {
    mac::disco()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn disco() -> (f64, f64) {
    (0.0, 0.0)
}

/// «A dormir»: suspende el computador (Life OS ya apagó las luces y anotó la hora antes de pedirlo).
#[tauri::command]
fn suspender() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1200));
        suspender_so();
    });
}

#[cfg(windows)]
fn suspender_so() {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, LUID},
        Security::{
            AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES,
            TOKEN_PRIVILEGES, TOKEN_QUERY,
        },
        System::{
            Power::SetSuspendState,
            Threading::{GetCurrentProcess, OpenProcessToken},
        },
    };
    // SAFETY: activa el permiso de apagar/suspender de este mismo programa (Windows lo pide) y suspende.
    unsafe {
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token) != 0 {
            let mut luid: LUID = std::mem::zeroed();
            let nombre: Vec<u16> = "SeShutdownPrivilege".encode_utf16().chain(std::iter::once(0)).collect();
            if LookupPrivilegeValueW(null(), nombre.as_ptr(), &mut luid) != 0 {
                let tp = TOKEN_PRIVILEGES {
                    PrivilegeCount: 1,
                    Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
                };
                AdjustTokenPrivileges(token, 0, &tp, 0, null_mut(), null_mut());
            }
            CloseHandle(token);
        }
        SetSuspendState(0, 0, 0);
    }
}

#[cfg(target_os = "macos")]
fn suspender_so() {
    let _ = std::process::Command::new("pmset").arg("sleepnow").spawn();
}

#[cfg(not(any(windows, target_os = "macos")))]
fn suspender_so() {}

/// Mac (parte 2, 25 dic 2026): programa al frente (solo el nombre, sin título), pantalla completa y tiempo sin uso.
/// La cámara, el micrófono, los juegos y el disco los completa `vigilar_contexto`.
#[cfg(target_os = "macos")]
fn ventana_activa_so() -> Option<Activa> {
    let f = mac::frente()?;
    Some(Activa {
        exe: f.exe,
        titulo: String::new(),
        completa: f.completa,
        inactivo: f.inactivo,
        monitor: f.monitor,
        camara: false,
        microfono: false,
        registrar: true,
        ordenes: true,
        juegos: Vec::new(),
        disco_libre: 0.0,
        disco_total: 0.0,
    })
}

#[cfg(not(any(windows, target_os = "macos")))]
fn ventana_activa_so() -> Option<Activa> {
    None
}

/// Cada 1,5 s: le cuenta a la isla qué estás haciendo (programa al frente y tiempo sin uso) para que Ameth cambie
/// de modo, y la esconde mientras un programa ocupa toda la pantalla (un juego o un video).
fn vigilar_contexto(app: &AppHandle) {
    let app = app.clone();
    let propio = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    let mut vuelta: u32 = 0;
    let (mut camara, mut microfono) = (false, false);
    let mut juegos: Vec<String> = Vec::new();
    let (mut libre, mut total) = (0.0, 0.0);
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let Some(mut v) = ventana_activa_so() else { continue };
        // Cámara y micrófono: cada ~15 s basta (es leer el registro de privacidad de Windows).
        if vuelta % 10 == 0 {
            camara = en_uso("webcam");
            microfono = en_uso("microphone");
            app.state::<Estado>().llamada.store(camara || microfono, Ordering::SeqCst);
            juegos = juegos_abiertos();
        }
        // El disco, cada ~10 minutos.
        if vuelta % 400 == 0 {
            (libre, total) = disco();
        }
        vuelta = vuelta.wrapping_add(1);
        v.camara = camara;
        v.microfono = microfono;
        {
            let a = app.state::<Estado>().ajustes.lock().unwrap().clone();
            v.registrar = a.actividad;
            v.ordenes = a.ordenes;
        }
        aprender_programa(&app, &v.exe);
        v.juegos = juegos.clone();
        v.disco_libre = libre;
        v.disco_total = total;
        let exe = v.exe.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        // El escritorio (explorer) y la propia app no cuentan como pantalla completa. Y solo esconde la isla si ese
        // programa está en el mismo monitor que ella (el juego en la pantalla principal no tapa la isla de la secundaria).
        let misma_pantalla = app.get_webview_window("isla").map_or(false, |w| {
            match (w.outer_position(), w.outer_size()) {
                (Ok(p), Ok(t)) => {
                    let (cx, cy) = (p.x + t.width as i32 / 2, p.y + t.height as i32 / 2);
                    let (l, a, d, b) = v.monitor;
                    cx >= l && cx < d && cy >= a && cy < b
                }
                _ => true,
            }
        });
        // En el Mac no se lee el título de la ventana; el Finder es el escritorio.
        let con_titulo = NOTCH || !v.titulo.is_empty();
        let completa = v.completa && misma_pantalla && con_titulo && exe != "explorer.exe" && exe != "finder" && exe != propio;
        let estado = app.state::<Estado>();
        // Mientras la isla pregunta algo, tocarla o acercar el mouse no la esconde ni la mueve.
        if estado.pregunta.lock().unwrap().is_some() && exe == propio {
            continue;
        }
        if estado.completa.swap(completa, Ordering::SeqCst) != completa && estado.pregunta.lock().unwrap().is_none() {
            let al_frente = ventana_principal(&app).map(|w| w.is_focused().unwrap_or(false)).unwrap_or(false);
            poner_isla(&app, !al_frente);
        }
        if let (Some(w), Ok(json)) = (app.get_webview_window("isla"), serde_json::to_string(&v)) {
            let _ = w.eval(&format!("window.AmethContexto&&window.AmethContexto({json})"));
        }
    });
}

// ---------------------------------------------------------------- órdenes de Life OS y Ameth (lista cerrada)
//
// Life OS deja la orden en una cola; la isla la ve y llama a `ejecutar`. Aquí solo hay acciones fijas: abrir un
// programa que esta app ya vio en este PC (la ruta nunca viene del servidor), abrir páginas https de los dominios de
// DOMINIOS en Opera, abrir Steam, música y volumen, bloquear, apagar con 1 minuto de aviso y suspender.

/// Páginas que una orden puede abrir (modo trabajo, compartir en X…). Cualquier otra se rechaza.
const DOMINIOS: [&str; 4] = ["imprental7.info", "hifururu.com", "x.com", "twitter.com"];

fn ruta_programas(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("programas.json"))
}

fn leer_programas(app: &AppHandle) -> BTreeMap<String, String> {
    ruta_programas(app)
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Anota dónde está un programa que tuviste adelante (solo en este PC). Así una orden puede abrirlo después.
fn aprender_programa(app: &AppHandle, ruta: &str) {
    let ruta = ruta.trim();
    if ruta.is_empty() || !ruta.to_lowercase().ends_with(".exe") || !(ruta.contains('\\') || ruta.contains('/')) {
        return;
    }
    let nombre = ruta.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let estado = app.state::<Estado>();
    let mut p = estado.programas.lock().unwrap();
    if p.get(&nombre).map(|r| r == ruta).unwrap_or(false) || p.len() >= 400 {
        return;
    }
    p.insert(nombre, ruta.to_string());
    let copia = p.clone();
    drop(p);
    if let Some(f) = ruta_programas(app) {
        if let Some(dir) = f.parent() {
            let _ = fs::create_dir_all(dir);
        }
        let _ = fs::write(f, serde_json::to_string_pretty(&copia).unwrap_or_default());
    }
}

/// Nombres de los programas que la app conoce (para que Life OS muestre cuáles se pueden abrir). Sin rutas.
#[tauri::command]
fn programas_conocidos(estado: tauri::State<Estado>) -> Vec<String> {
    estado.programas.lock().unwrap().keys().cloned().collect()
}

fn opera(app: &AppHandle) -> Option<String> {
    if let Some(r) = app.state::<Estado>().programas.lock().unwrap().get("opera.exe") {
        return Some(r.clone());
    }
    let local = std::env::var("LOCALAPPDATA").ok()?;
    let r = format!("{local}\\Programs\\Opera\\opera.exe");
    std::path::Path::new(&r).exists().then_some(r)
}

fn url_permitida(u: &str) -> bool {
    Url::parse(u)
        .ok()
        .filter(|x| x.scheme() == "https")
        .and_then(|x| x.host_str().map(|h| h.to_lowercase()))
        .map(|h| DOMINIOS.iter().any(|d| h == *d || h.ends_with(&format!(".{d}"))))
        .unwrap_or(false)
}

#[cfg(windows)]
fn tecla_multimedia(vk: u8, veces: u32) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{keybd_event, KEYEVENTF_KEYUP};
    for _ in 0..veces {
        // SAFETY: simula apretar y soltar una tecla multimedia (como las del teclado).
        unsafe {
            keybd_event(vk, 0, 0, 0);
            keybd_event(vk, 0, KEYEVENTF_KEYUP, 0);
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    }
}

/// Música y volumen: en Windows con las teclas multimedia; en el Mac, volumen y silencio con AppleScript.
#[cfg(windows)]
fn sonido(orden: &str) -> Result<String, String> {
    let (vk, veces, texto) = match orden {
        "musica" => (0xB3, 1, "Música: pausa / seguir"),
        "volumen_mas" => (0xAF, 5, "Volumen más alto"),
        "volumen_menos" => (0xAE, 5, "Volumen más bajo"),
        _ => (0xAD, 1, "Sonido silenciado / activado"),
    };
    tecla_multimedia(vk, veces);
    Ok(texto.into())
}

#[cfg(target_os = "macos")]
fn sonido(orden: &str) -> Result<String, String> {
    mac::sonido(orden)
}

#[cfg(not(any(windows, target_os = "macos")))]
fn sonido(_orden: &str) -> Result<String, String> {
    Err("No disponible en este sistema".into())
}

#[cfg(windows)]
fn bloquear_so() {
    // SAFETY: bloquea la sesión, como Windows + L.
    unsafe {
        windows_sys::Win32::System::Shutdown::LockWorkStation();
    }
}

#[cfg(not(windows))]
fn bloquear_so() {
    let _ = std::process::Command::new("pmset").arg("displaysleepnow").spawn();
}

#[cfg(windows)]
fn apagar_so() {
    let _ = std::process::Command::new("shutdown")
        .args(["/s", "/t", "60", "/c", "Life OS: el PC se apaga en 1 minuto. Para cancelar escribe shutdown /a en Ejecutar (Windows + R)."])
        .spawn();
}

#[cfg(not(windows))]
fn apagar_so() {
    let _ = std::process::Command::new("osascript").args(["-e", "tell app \"System Events\" to shut down"]).spawn();
}

/// Ejecuta una orden de la lista cerrada. `valor`: el programa (nombre del .exe) o las páginas (lista JSON).
#[tauri::command]
fn ejecutar(app: AppHandle, orden: String, valor: Option<String>) -> Result<String, String> {
    if !app.state::<Estado>().ajustes.lock().unwrap().ordenes {
        return Err("Las órdenes están desactivadas en la bandeja de la app.".into());
    }
    let valor = valor.unwrap_or_default();
    match orden.as_str() {
        "abrir" => {
            let nombre = valor.to_lowercase();
            let estado = app.state::<Estado>();
            let (ruta, hoyo) = {
                let p = estado.programas.lock().unwrap();
                (p.get(&nombre).cloned(), p.get("hyp.exe").cloned())
            };
            match (ruta, hoyo) {
                (Some(r), _) => {
                    app.opener().open_path(r, None::<&str>).map_err(|e| e.to_string())?;
                    Ok(format!("Abrí {nombre}"))
                }
                // Los juegos de HoYoverse no dejan ver dónde están instalados: se abre su launcher.
                (None, Some(h)) if JUEGOS.contains(&nombre.as_str()) => {
                    app.opener().open_path(h, None::<&str>).map_err(|e| e.to_string())?;
                    Ok("Abrí HoYoPlay (el juego no deja ver dónde está instalado: toca Jugar)".into())
                }
                _ => Err(format!("No conozco {nombre} en este PC (ábrelo una vez a mano).")),
            }
        }
        "steam" => {
            app.opener().open_url("steam://open/main", None::<&str>).map_err(|e| e.to_string())?;
            Ok("Abrí Steam".into())
        }
        "paginas" => {
            let urls: Vec<String> = serde_json::from_str(&valor).map_err(|_| "Lista de páginas inválida".to_string())?;
            let urls: Vec<String> = urls.into_iter().filter(|u| url_permitida(u)).take(8).collect();
            if urls.is_empty() {
                return Err("Ninguna página permitida".into());
            }
            match opera(&app) {
                Some(o) => {
                    std::process::Command::new(o).args(&urls).spawn().map_err(|e| e.to_string())?;
                }
                None => {
                    for u in &urls {
                        let _ = app.opener().open_url(u, None::<&str>);
                    }
                }
            }
            Ok(format!("Abrí {} página(s)", urls.len()))
        }
        "musica" | "volumen_mas" | "volumen_menos" | "silenciar" => sonido(&orden),
        "bloquear" => {
            bloquear_so();
            Ok("Pantalla bloqueada".into())
        }
        "apagar" => {
            apagar_so();
            Ok("El PC se apaga en 1 minuto".into())
        }
        "suspender" => {
            suspender();
            Ok("Suspendiendo".into())
        }
        // Etapa 4: archivos (solo mueve de vuelta lo que la app movió, busca por nombre y abre lo encontrado).
        "deshacer_archivo" => archivos::deshacer(&app, &valor),
        "buscar_archivos" => archivos::buscar(&app, &valor),
        "abrir_archivo" => archivos::abrir(&app, &valor, false),
        "carpeta_archivo" => archivos::abrir(&app, &valor, true),
        otra => Err(format!("Orden desconocida: {otra}")),
    }
}

/// Modo cine: los avisos de la app no suenan mientras dure.
#[tauri::command]
fn modo_cine(estado: tauri::State<Estado>, si: bool) {
    estado.cine.store(si, Ordering::SeqCst);
}

/// La isla se muestra un momento aunque haya un video en pantalla completa (para preguntar «¿Modo cine?»), arriba al
/// centro del monitor de ese video (`monitor` = izquierda, arriba, derecha, abajo en píxeles), y después vuelve a su
/// lugar de siempre.
#[tauri::command]
fn isla_pregunta(app: AppHandle, ver: bool, monitor: Option<(i32, i32, i32, i32)>) {
    let Some(w) = app.get_webview_window("isla") else { return };
    let escala = w.scale_factor().unwrap_or(1.0);
    let ancho = w.outer_size().map(|t| t.width as f64 / escala).unwrap_or(110.0);
    if ver {
        if let Some((l, a, d, _)) = monitor {
            *app.state::<Estado>().pregunta.lock().unwrap() = Some(((l + d) / 2, a + (ARRIBA * escala).round() as i32 + 4));
        }
        centrar_isla(&w, ancho);
        let _ = w.eval("window.ManeOculta = false;");
        let _ = w.show();
        nivel_notch_con(&w, true);
    } else {
        *app.state::<Estado>().pregunta.lock().unwrap() = None;
        centrar_isla(&w, ancho);
        nivel_notch(&w);
        let al_frente = ventana_principal(&app).map(|v| v.is_focused().unwrap_or(false)).unwrap_or(false);
        poner_isla(&app, !al_frente);
    }
}

// ---------------------------------------------------------------- lo que la página le pide a la app

#[tauri::command]
fn abrir_principal(app: AppHandle, ruta: Option<String>) {
    mostrar_principal(&app, ruta);
}

/// «Hablar con Ameth»: desde la ventana de Life OS (`donde = "panel"`) abre el panel a la derecha de esa misma ventana;
/// desde la isla o la bandeja, la ventana flotante aparte.
/// Tiene que ser `async`: en Windows, crear una ventana desde un comando normal (que corre en el hilo principal)
/// deja la app pegada.
#[tauri::command]
async fn abrir_ameth(app: AppHandle, url: Option<String>, donde: Option<String>) {
    if donde.as_deref() == Some("panel") {
        mostrar_panel(&app, url);
    } else {
        mostrar_ameth(&app, url);
    }
}

/// Lo que piden los botones de la cabecera del panel (que dibuja Life OS): estado, cerrar o cambiar el ancho.
#[tauri::command]
async fn panel_ameth(app: AppHandle, accion: String, ancho: Option<u32>) -> serde_json::Value {
    match accion.as_str() {
        "cerrar" => cerrar_panel(&app),
        "ancho" => {
            if let Some(a) = ancho {
                app.state::<Estado>().ajustes.lock().unwrap().ancho_panel_ameth = a.clamp(ANCHO_PANEL_MIN, ANCHO_PANEL_MAX);
                guardar_ajustes(&app);
                ubicar_panel(&app);
            }
        }
        _ => {}
    }
    estado_panel(&app)
}

/// Aviso del sistema (con sonido). En concentración el servidor ya solo manda los importantes.
#[tauri::command]
fn avisar(app: AppHandle, estado: tauri::State<Estado>, titulo: String, texto: String, ruta: Option<String>) {
    let _ = ruta;
    // Silenciado desde la bandeja, o en una llamada (cámara o micrófono en uso): no suena ni aparece.
    if estado.ajustes.lock().unwrap().silencio || estado.llamada.load(Ordering::SeqCst) || estado.cine.load(Ordering::SeqCst) {
        return;
    }
    let aviso = app.notification().builder().title(titulo).body(texto);
    // Windows ya suena con su sonido de aviso; en Mac hay que pedirlo.
    #[cfg(target_os = "macos")]
    let aviso = aviso.sound("Glass");
    let _ = aviso.show();
}

/// El sonido de los globos de aviso de la isla (el de avisos del sistema). Suena justo cuando aparece el globo.
/// Callado si está «Silenciar avisos», en una llamada o en modo cine.
/// Va por su propio carril (async): no espera detrás de otras tareas de la app. `pedido` = hora (ms desde 1970) en que
/// la isla mostró el globo; si la orden llega más de 1 s tarde, no suena (mejor callado que a destiempo).
/// Devuelve cuánto tardó, para que la isla lo anote si pasa.
#[tauri::command]
async fn sonar(app: AppHandle, pedido: Option<f64>) -> serde_json::Value {
    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as f64)
        .unwrap_or(0.0);
    let tarde = pedido.map(|p| (ahora - p).max(0.0)).unwrap_or(0.0);
    let callado = {
        let estado = app.state::<Estado>();
        let silencio = estado.ajustes.lock().unwrap().silencio;
        silencio || estado.llamada.load(Ordering::SeqCst) || estado.cine.load(Ordering::SeqCst)
    };
    let suena = !callado && tarde <= 1000.0;
    if suena {
        sonar_so();
    }
    serde_json::json!({ "tarde": tarde as u64, "sono": suena, "callado": callado })
}

#[cfg(windows)]
fn sonar_so() {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
    let nombre: Vec<u16> = "SystemNotification".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: el nombre termina en 0 y SND_ASYNC no bloquea; Windows copia lo que necesita.
    unsafe {
        PlaySoundW(nombre.as_ptr(), std::ptr::null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT);
    }
}

#[cfg(not(windows))]
fn sonar_so() {
    let _ = std::process::Command::new("afplay").arg("/System/Library/Sounds/Glass.aiff").spawn();
}

/// Mantener apretada la esfera y moverla: la ventana se arrastra con el mouse (a cualquier monitor).
#[tauri::command]
fn arrastrar_isla(app: AppHandle) {
    if NOTCH {
        return; // la notch del Mac no se mueve
    }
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
        // 20 como mínimo: en el Mac la notch en reposo mide 24 (el alto de la barra de menú) y no debe tapar más
        let alto = alto.clamp(20.0, 1000.0).ceil();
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
    if ventana_principal(app).is_some_and(|w| w.is_focused().unwrap_or(false)) {
        atajo_panel(app, true);
    }
}

fn al_menu(app: &AppHandle, id: &str) {
    let estado = app.state::<Estado>();
    match id {
        "abrir" => mostrar_principal(app, None),
        // Fuera del hilo principal, por lo mismo que abrir_ameth.
        "ameth" => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { mostrar_ameth(&app, None) });
        }
        "isla" => {
            let si = {
                let mut a = estado.ajustes.lock().unwrap();
                a.isla = !a.isla;
                a.isla
            };
            let al_frente = ventana_principal(app).map(|w| w.is_focused().unwrap_or(false)).unwrap_or(false);
            poner_isla(app, si && !al_frente);
            guardar_ajustes(app);
        }
        "piel" => {
            let si = {
                let mut a = estado.ajustes.lock().unwrap();
                a.piel_ameth = !a.piel_ameth;
                a.piel_ameth
            };
            guardar_ajustes(app);
            if let Some(w) = app.get_webview_window("ameth") {
                let _ = w.eval(&format!("window.__lifeosPiel = {si}; window.__lifeosPielPoner && window.__lifeosPielPoner({si})"));
            }
        }
        "silencio" => {
            let mut a = estado.ajustes.lock().unwrap();
            a.silencio = !a.silencio;
            drop(a);
            guardar_ajustes(app);
        }
        // La isla avisa a Life OS (apaga las luces y anota la hora) y después pide suspender.
        "dormir" => {
            if let Some(w) = app.get_webview_window("isla") {
                let _ = w.eval("window.AmethADormir ? window.AmethADormir() : (window.__TAURI__ && window.__TAURI__.core.invoke('suspender'))");
            }
        }
        "actividad" => {
            let mut a = estado.ajustes.lock().unwrap();
            a.actividad = !a.actividad;
            drop(a);
            guardar_ajustes(app);
        }
        "ordenes" => {
            let mut a = estado.ajustes.lock().unwrap();
            a.ordenes = !a.ordenes;
            drop(a);
            guardar_ajustes(app);
        }
        "ordenar" => {
            let mut a = estado.ajustes.lock().unwrap();
            a.ordenar = !a.ordenar;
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
            for etiqueta in ["isla", "principal", "ameth", "ameth-panel", "ameth-cab"] {
                if let Some(w) = app.get_webview(etiqueta) {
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
        let _ = m.piel.set_checked(a.piel_ameth);
        let _ = m.actividad.set_checked(a.actividad);
        let _ = m.ordenes.set_checked(a.ordenes);
        let _ = m.ordenar.set_checked(a.ordenar);
        for (i, c) in m.atajos.iter().enumerate() {
            let _ = c.set_checked(ATAJOS[i].0 == a.atajo);
        }
        let _ = m.inicio.set_checked(app.autolaunch().is_enabled().unwrap_or(false));
    }
}

fn crear_bandeja(app: &AppHandle) -> tauri::Result<()> {
    let a = app.state::<Estado>().ajustes.lock().unwrap().clone();
    let abrir = MenuItemBuilder::with_id("abrir", "Abrir Life OS").build(app)?;
    let ameth = MenuItemBuilder::with_id("ameth", "Hablar con Ameth").build(app)?;
    let piel = CheckMenuItemBuilder::with_id("piel", "Colores de Life OS en Ameth").checked(a.piel_ameth).build(app)?;
    let isla = CheckMenuItemBuilder::with_id("isla", "Mostrar a Ameth arriba").checked(a.isla).build(app)?;
    let silencio = CheckMenuItemBuilder::with_id("silencio", "Silenciar avisos").checked(a.silencio).build(app)?;
    let actividad = CheckMenuItemBuilder::with_id("actividad", "Registrar actividad del PC").checked(a.actividad).build(app)?;
    let ordenes = CheckMenuItemBuilder::with_id("ordenes", "Permitir órdenes desde Life OS y Ameth").checked(a.ordenes).build(app)?;
    let ordenar = CheckMenuItemBuilder::with_id("ordenar", "Ordenar Descargas cada día").checked(a.ordenar).build(app)?;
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
    let centro = MenuItemBuilder::with_id("centro", "Volver a Ameth al centro").build(app)?;
    let dormir = MenuItemBuilder::with_id("dormir", "A dormir (suspender y apagar las luces)").build(app)?;

    let recargar = MenuItemBuilder::with_id("recargar", "Recargar a Ameth y Life OS").build(app)?;
    let actualizar = MenuItemBuilder::with_id("actualizar", format!("Buscar actualización (v{})", env!("CARGO_PKG_VERSION")))
        .build(app)?;
    let salir = MenuItemBuilder::with_id("salir", "Salir").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&abrir)
        .item(&ameth)
        .item(&isla)
        .item(&centro)
        .item(&silencio)
        .item(&actividad)
        .item(&ordenes)
        .item(&ordenar)
        .separator()

        .item(&sub)
        .item(&piel)
        .item(&inicio)
        .separator()
        .item(&dormir)
        .item(&recargar)
        .item(&actualizar)
        .item(&salir)
        .build()?;
    *app.state::<Estado>().menu.lock().unwrap() = Some(Marcas { isla, silencio, atajos, inicio, piel, actividad, ordenes, ordenar });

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
                .with_handler(|app, atajo, ev| {
                    if ev.state() != ShortcutState::Pressed {
                        return;
                    }
                    let es_panel = ATAJO_PANEL.parse::<tauri_plugin_global_shortcut::Shortcut>().is_ok_and(|p| p == *atajo);
                    if es_panel {
                        // Crear el panel arma páginas nuevas: fuera del hilo de la ventana (en Windows, si no, se pega).
                        let app = app.clone();
                        tauri::async_runtime::spawn(async move { alternar_panel(&app) });
                    } else {
                        alternar_principal(app);
                    }
                })
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            abrir_principal,
            abrir_ameth,
            panel_ameth,
            avisar,
            ajustar_isla,
            arrastrar_isla,
            companera_archivo,
            zona_companera,
            arrastrar_companera,
            ventana_activa,
            suspender,
            ejecutar,
            programas_conocidos,
            modo_cine,
            isla_pregunta,
            abiertos,
            companera_categorias,
            companera_globo,
            companera_estado,
            archivos::ordenar_descargas,
            archivos::para_lifeos,
            archivos::leer_archivo,
            archivos::archivo_subido,
            archivos::info_encontrado,
            archivos::leer_encontrado,
            archivos::guardar_recibido,
            sonar
        ])
        .setup(|app| {
            // Mac: sin ícono en el Dock. Tiene que quedar dicho aquí, antes de que la app termine de abrir: si se cambia
            // después, el Mac lo vuelve a poner al terminar de abrirla (eso pasó en la 0.15.1). Info.plist dice lo mismo.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            let h = app.handle().clone();
            let ajustes = leer_ajustes(&h);
            app.manage(Estado {
                ajustes: Mutex::new(ajustes.clone()),
                arrastrando: AtomicBool::new(false),
                menu: Mutex::new(None),
                arrastrando_companera: AtomicBool::new(false),
                zona: Mutex::new((0.0, 0.0, 0.0, 0.0)),
                completa: AtomicBool::new(false),
                llamada: AtomicBool::new(false),
                cine: AtomicBool::new(false),
                programas: Mutex::new(leer_programas(&h)),
                pregunta: Mutex::new(None),
                soltados: Mutex::new(Vec::new()),
                encontrados: Mutex::new(Vec::new()),
                categorias: Mutex::new(BTreeMap::new()),
                globo: Mutex::new((0, String::new(), String::new())),
            });
            // Al prender el computador parte escondida: solo Ameth arriba y el ícono en la bandeja.
            let oculta = std::env::args().any(|a| a == "--oculta");
            crear_principal(&h, !oculta)?;
            crear_isla(&h, ajustes.isla && oculta)?;
            // La compañera chibi de la v0.3.0 se quitó: Ameth vive en la isla (plan del 30 nov 2026).
            vigilar_contexto(&h);
            vigilar_mouse_notch(&h);
            crear_bandeja(&h)?;
            if NOTCH {
                menu_mac(&h)?;
            }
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
