# Life OS para el escritorio

Marco de escritorio (Tauri 2) para Life OS (vida.hifururu.com). El cerebro está en el servidor; aquí solo vive:

- **La isla de Ameth**: una pastilla arriba al centro de la pantalla, siempre visible. Al tocarla se abre Life OS.
- **Life OS completo** en su propia ventana. Cerrarla solo la esconde: la app sigue en la bandeja.
- **Avisos del sistema con sonido** cuando Ameth tiene algo que decir (en concentración, solo los importantes).
- **Atajo de teclado** para abrir y esconder Life OS (se elige desde el ícono de la bandeja).
- **Ícono en la bandeja** (Windows) o barra de menú (Mac): mostrar/ocultar a Ameth, silenciar avisos, atajo,
  abrir al prender el computador, salir.

## Ameth según lo que haces (v0.4.0)

Cada 1,5 s la app le cuenta a la isla qué programa tienes adelante, si ocupa toda la pantalla y cuánto llevas sin
tocar el teclado ni el mouse (solo Windows por ahora). La isla (página del servidor, `static/mane/isla-videos.js`)
elige el modo de Ameth: jugando, durmiendo, trabajo, dibujo, viendo algo, navegando o normal, y va turnando sus
videos. Con un programa en pantalla completa la isla se esconde.

La compañera chibi de la v0.3.0 ya no se abre; su código queda para las escenas de la Fase 3.

## Instalar

Los instaladores se arman solos en GitHub (pestaña **Actions**) y quedan en **Releases**.

- **Windows**: descarga el `…_x64-setup.exe`. La primera vez Windows dirá «Windows protegió su PC»:
  toca «Más información» → «Ejecutar de todos modos» (la app no va firmada).
- **Mac**: descarga el `.dmg`, arrastra Life OS a Aplicaciones y ábrela con **clic derecho → Abrir** la primera vez.

## Archivos

- `src-tauri/src/lib.rs`: ventanas, bandeja, atajo y avisos.
- `src-tauri/capabilities/remoto.json`: deja que vida.hifururu.com le pida cosas a la app.
- `src/companera.html` y `src-tauri/capabilities/local.json`: la compañera.
- La página reconoce la app por «LifeOSApp» en el navegador interno (esconde la burbuja de Ameth y usa la isla).
