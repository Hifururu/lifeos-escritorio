//! Lo que la app lee del Mac (parte 2 del plan del Mac, 25 dic 2026). Todo es de solo lectura y sin permisos
//! especiales del sistema (ni accesibilidad, ni grabación de pantalla, ni cámara):
//! - el programa que está al frente: solo su nombre (el título de la ventana pediría «grabación de pantalla»);
//! - cuántos segundos llevas sin tocar el teclado ni el mouse;
//! - si la ventana del frente ocupa toda la pantalla principal (un video o un juego);
//! - si algún programa está usando el micrófono (una llamada). La cámara no se mira: preguntar por ella podría
//!   hacer que el Mac pida permiso de cámara, y para saber si estás en una llamada basta el micrófono;
//! - el espacio libre del disco y qué programas están abiertos (solo nombres).
#![cfg(target_os = "macos")]

use objc2::rc::autoreleasepool;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use std::ffi::{c_char, c_void, CStr, CString};

#[repr(C)]
#[derive(Clone, Copy)]
struct Punto {
    x: f64,
    y: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Tamano {
    ancho: f64,
    alto: f64,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    origen: Punto,
    tamano: Tamano,
}
#[repr(C)]
struct Direccion {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGEventSourceSecondsSinceLastEventType(estado: i32, tipo: u32) -> f64;
    fn CGWindowListCopyWindowInfo(opcion: u32, relativa: u32) -> *const c_void;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayBounds(pantalla: u32) -> Rect;
    fn CGDisplayPixelsWide(pantalla: u32) -> usize;
}

#[link(name = "CoreAudio", kind = "framework")]
extern "C" {
    fn AudioObjectGetPropertyData(
        objeto: u32,
        direccion: *const Direccion,
        calif_tam: u32,
        calif: *const c_void,
        tam: *mut u32,
        datos: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFRelease(p: *const c_void);
}

const fn cc(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}

/// Texto de un NSString (vacío si no hay).
unsafe fn texto(s: *mut AnyObject) -> String {
    if s.is_null() {
        return String::new();
    }
    let c: *const c_char = msg_send![s, UTF8String];
    if c.is_null() {
        String::new()
    } else {
        CStr::from_ptr(c).to_string_lossy().into_owned()
    }
}

unsafe fn nsstring(t: &str) -> *mut AnyObject {
    let c = CString::new(t).unwrap_or_default();
    msg_send![class!(NSString), stringWithUTF8String: c.as_ptr()]
}

/// Número de un diccionario (0 si no está).
unsafe fn numero(dic: *mut AnyObject, clave: &str) -> f64 {
    let v: *mut AnyObject = msg_send![dic, objectForKey: nsstring(clave)];
    if v.is_null() {
        0.0
    } else {
        msg_send![v, doubleValue]
    }
}

/// Ruta del ejecutable de un NSRunningApplication.
unsafe fn ejecutable(app: *mut AnyObject) -> String {
    if app.is_null() {
        return String::new();
    }
    let url: *mut AnyObject = msg_send![app, executableURL];
    if url.is_null() {
        return texto(msg_send![app, localizedName]);
    }
    texto(msg_send![url, path])
}

pub struct Frente {
    /// Ruta del ejecutable (la isla y Life OS se quedan con lo que va después de la última «/»).
    pub exe: String,
    pub completa: bool,
    pub inactivo: u64,
    /// Pantalla principal en píxeles (izquierda, arriba, derecha, abajo).
    pub monitor: (i32, i32, i32, i32),
}

/// El programa al frente, si ocupa toda la pantalla principal y los segundos sin tocar teclado ni mouse.
pub fn frente() -> Option<Frente> {
    autoreleasepool(|_| unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        if ws.is_null() {
            return None;
        }
        let app: *mut AnyObject = msg_send![ws, frontmostApplication];
        if app.is_null() {
            return None;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        let exe = ejecutable(app);
        let pantalla = CGMainDisplayID();
        let b = CGDisplayBounds(pantalla);
        let escala = if b.tamano.ancho > 0.0 { CGDisplayPixelsWide(pantalla) as f64 / b.tamano.ancho } else { 1.0 };
        let monitor = (
            (b.origen.x * escala) as i32,
            (b.origen.y * escala) as i32,
            ((b.origen.x + b.tamano.ancho) * escala) as i32,
            ((b.origen.y + b.tamano.alto) * escala) as i32,
        );
        // La primera ventana normal (capa 0) de ese programa en la lista va adelante. Solo se leen su dueño, su capa y
        // su tamaño, que el Mac entrega sin permisos (los títulos no).
        let mut completa = false;
        // kCGWindowListOptionOnScreenOnly (1) | kCGWindowListExcludeDesktopElements (16)
        let lista = CGWindowListCopyWindowInfo(1 | 16, 0);
        if !lista.is_null() {
            let arr = lista as *mut AnyObject;
            let n: usize = msg_send![arr, count];
            for i in 0..n.min(400) {
                let d: *mut AnyObject = msg_send![arr, objectAtIndex: i];
                if d.is_null() || numero(d, "kCGWindowOwnerPID") as i32 != pid || numero(d, "kCGWindowLayer") as i32 != 0 {
                    continue;
                }
                let r: *mut AnyObject = msg_send![d, objectForKey: nsstring("kCGWindowBounds")];
                if !r.is_null() {
                    let (x, y, w, h) = (numero(r, "X"), numero(r, "Y"), numero(r, "Width"), numero(r, "Height"));
                    completa = x <= b.origen.x + 1.0
                        && y <= b.origen.y + 1.0
                        && x + w >= b.origen.x + b.tamano.ancho - 1.0
                        && y + h >= b.origen.y + b.tamano.alto - 1.0;
                }
                break;
            }
            CFRelease(lista);
        }
        // kCGEventSourceStateCombinedSessionState (0), kCGAnyInputEventType (todas)
        let inactivo = CGEventSourceSecondsSinceLastEventType(0, u32::MAX);
        let inactivo = if inactivo.is_finite() && inactivo > 0.0 { inactivo as u64 } else { 0 };
        Some(Frente { exe, completa, inactivo, monitor })
    })
}

/// ¿Algún programa está usando el micrófono de entrada que está elegido? (lo que hace una llamada)
pub fn microfono_en_uso() -> bool {
    // SAFETY: dos lecturas de propiedades de CoreAudio con variables propias del tamaño correcto.
    unsafe {
        let mut dispositivo: u32 = 0;
        let mut tam = std::mem::size_of::<u32>() as u32;
        // kAudioObjectSystemObject (1), kAudioHardwarePropertyDefaultInputDevice ('dIn '), global, elemento principal
        let d = Direccion { selector: cc(b"dIn "), scope: cc(b"glob"), element: 0 };
        if AudioObjectGetPropertyData(1, &d, 0, std::ptr::null(), &mut tam, &mut dispositivo as *mut u32 as *mut c_void) != 0
            || dispositivo == 0
        {
            return false;
        }
        let mut corriendo: u32 = 0;
        let mut tam = std::mem::size_of::<u32>() as u32;
        // kAudioDevicePropertyDeviceIsRunningSomewhere ('gone')
        let d = Direccion { selector: cc(b"gone"), scope: cc(b"glob"), element: 0 };
        AudioObjectGetPropertyData(dispositivo, &d, 0, std::ptr::null(), &mut tam, &mut corriendo as *mut u32 as *mut c_void) == 0
            && corriendo != 0
    }
}

/// Espacio libre y total del disco del sistema, en GB.
pub fn disco() -> (f64, f64) {
    let raiz = CString::new("/").unwrap_or_default();
    // SAFETY: statvfs llena una estructura propia.
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(raiz.as_ptr(), &mut s) != 0 {
            return (0.0, 0.0);
        }
        let bloque = s.f_frsize as f64;
        (s.f_bavail as f64 * bloque / 1e9, s.f_blocks as f64 * bloque / 1e9)
    }
}

/// Cuáles de estos nombres (en minúsculas, sin ruta) son programas abiertos ahora.
pub fn abiertos(buscados: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    autoreleasepool(|_| unsafe {
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        if ws.is_null() {
            return;
        }
        let lista: *mut AnyObject = msg_send![ws, runningApplications];
        if lista.is_null() {
            return;
        }
        let n: usize = msg_send![lista, count];
        for i in 0..n.min(500) {
            let app: *mut AnyObject = msg_send![lista, objectAtIndex: i];
            let exe = ejecutable(app);
            let nombre = exe.rsplit('/').next().unwrap_or("").to_lowercase();
            if !nombre.is_empty() && buscados.contains(&nombre) && !out.contains(&nombre) {
                out.push(nombre);
            }
        }
    });
    out
}

/// Volumen y silencio con AppleScript (no pide permisos). La música todavía no: cada reproductor pide su permiso.
pub fn sonido(accion: &str) -> Result<String, String> {
    let (guion, texto) = match accion {
        "volumen_mas" => ("set volume output volume ((output volume of (get volume settings)) + 10)", "Volumen más alto"),
        "volumen_menos" => ("set volume output volume ((output volume of (get volume settings)) - 10)", "Volumen más bajo"),
        "silenciar" => ("set volume output muted (not (output muted of (get volume settings)))", "Sonido silenciado / activado"),
        _ => return Err("Eso todavía no funciona en el Mac.".into()),
    };
    std::process::Command::new("osascript").args(["-e", guion]).spawn().map_err(|e| e.to_string())?;
    Ok(texto.into())
}
