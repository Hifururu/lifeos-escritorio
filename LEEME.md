# Life OS para el escritorio

Marco de escritorio (Tauri 2) para Life OS (vida.hifururu.com). El cerebro está en el servidor; aquí solo vive:

- **La isla de Mane**: una pastilla arriba al centro de la pantalla, siempre visible. Al tocarla se abre Life OS.
- **Life OS completo** en su propia ventana. Cerrarla solo la esconde: la app sigue en la bandeja.
- **Avisos del sistema con sonido** cuando Mane tiene algo que decir (en concentración, solo los importantes).
- **Atajo de teclado** para abrir y esconder Life OS (se elige desde el ícono de la bandeja).
- **Ícono en la bandeja** (Windows) o barra de menú (Mac): mostrar/ocultar a Mane, silenciar avisos, atajo,
  abrir al prender el computador, salir.

## Instalar

Los instaladores se arman solos en GitHub (pestaña **Actions**) y quedan en **Releases**.

- **Windows**: descarga el `…_x64-setup.exe`. La primera vez Windows dirá «Windows protegió su PC»:
  toca «Más información» → «Ejecutar de todos modos» (la app no va firmada).
- **Mac**: descarga el `.dmg`, arrastra Life OS a Aplicaciones y ábrela con **clic derecho → Abrir** la primera vez.

## Archivos

- `src-tauri/src/lib.rs`: ventanas, bandeja, atajo y avisos.
- `src-tauri/capabilities/remoto.json`: deja que vida.hifururu.com le pida cosas a la app.
- La página reconoce la app por «LifeOSApp» en el navegador interno (esconde la burbuja de Mane y usa la isla).
