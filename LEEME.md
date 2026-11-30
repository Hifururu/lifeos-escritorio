# Life OS para el escritorio

Marco de escritorio (Tauri 2) para Life OS (vida.hifururu.com). El cerebro está en el servidor; aquí solo vive:

- **La isla de Mane**: una pastilla arriba al centro de la pantalla, siempre visible. Al tocarla se abre Life OS.
- **Life OS completo** en su propia ventana. Cerrarla solo la esconde: la app sigue en la bandeja.
- **Avisos del sistema con sonido** cuando Mane tiene algo que decir (en concentración, solo los importantes).
- **Atajo de teclado** para abrir y esconder Life OS (se elige desde el ícono de la bandeja).
- **Ícono en la bandeja** (Windows) o barra de menú (Mac): mostrar/ocultar a Mane, silenciar avisos, atajo,
  abrir al prender el computador, salir.

## La compañera (prueba, v0.3.0)

Un personaje animado en Spine en una ventanita transparente, abajo a la derecha y siempre encima. Cambia de
animación según el programa que tienes adelante (solo en Windows por ahora):

- **Juego** (ZZZ, Honkai Star Rail): pose de batalla y de vez en cuando una habilidad. En pantalla completa se esconde.
- **Trabajo** (Claude, VS Code): concentrada.
- **Reposo** (lo demás): tranquila, con un gesto cada tanto.

Clic = una reacción; arrastrar = moverla (recuerda dónde quedó); doble clic = abrir Life OS. Fuera del personaje
los clics pasan al escritorio. Se muestra u oculta desde la bandeja.

Sus archivos **no van en este repositorio**: se leen de `Documentos/Servidor/Life OS escritorio/companera/`
(`spine-webgl.js`, `personaje.skel`, `personaje.atlas`, `personaje.png`). La bandeja tiene «Abrir la carpeta de la
compañera». Los modos, las animaciones y los programas de cada modo están al principio de `src/companera.html`.

## Instalar

Los instaladores se arman solos en GitHub (pestaña **Actions**) y quedan en **Releases**.

- **Windows**: descarga el `…_x64-setup.exe`. La primera vez Windows dirá «Windows protegió su PC»:
  toca «Más información» → «Ejecutar de todos modos» (la app no va firmada).
- **Mac**: descarga el `.dmg`, arrastra Life OS a Aplicaciones y ábrela con **clic derecho → Abrir** la primera vez.

## Archivos

- `src-tauri/src/lib.rs`: ventanas, bandeja, atajo y avisos.
- `src-tauri/capabilities/remoto.json`: deja que vida.hifururu.com le pida cosas a la app.
- `src/companera.html` y `src-tauri/capabilities/local.json`: la compañera.
- La página reconoce la app por «LifeOSApp» en el navegador interno (esconde la burbuja de Mane y usa la isla).
