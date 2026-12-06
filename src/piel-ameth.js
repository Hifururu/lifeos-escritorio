/* Piel de Life OS para la ventana «Hablar con Ameth» (claude.ai).
 *
 * La app la inyecta cada vez que carga la página. Solo cambia colores, fondo y letras: no lee ni toca lo que escribes.
 * Se usa una hoja de estilos construida (adoptedStyleSheets) porque claude.ai no deja agregar <style> sueltos.
 * Si Claude cambia sus nombres de colores, lo peor que pasa es que esa parte se ve como Claude normal.
 * La app antepone `window.__lifeosPiel = true|false;` según el ajuste de la bandeja.
 */
(function () {
  if (window.__lifeosPielLista) return;
  window.__lifeosPielLista = true;

  // Colores de Life OS (tema actual) en el formato que usa Claude: «tono saturación% luz%».
  var V = {
    // fondos: página, tarjetas, barra lateral, burbujas
    'bg-000': '258 62% 15%',
    'bg-100': '264 76% 10%',
    'bg-200': '262 78% 8%',
    'bg-300': '256 58% 19%',
    'bg-400': '254 56% 24%',
    'bg-500': '262 80% 6%',
    // textos
    'text-000': '199 100% 97%',
    'text-100': '205 100% 94%',
    'text-200': '211 100% 83%',
    'text-300': '217 61% 73%',
    'text-400': '218 42% 60%',
    'text-500': '220 28% 48%',
    // bordes (Claude los usa casi siempre con transparencia)
    'border-100': '187 100% 70%',
    'border-200': '187 100% 60%',
    'border-300': '189 95% 50%',
    'border-400': '190 90% 42%',
    // acentos: rosado de Life OS para lo principal, cian para lo secundario
    'accent-brand': '334 100% 65%',
    'accent-main-000': '334 100% 70%',
    'accent-main-100': '334 100% 65%',
    'accent-main-200': '334 90% 58%',
    'accent-main-900': '334 60% 18%',
    'accent-secondary-000': '186 100% 62%',
    'accent-secondary-100': '186 100% 50%',
    'accent-secondary-200': '188 100% 42%',
    'accent-secondary-900': '190 70% 14%',
    'accent-pro-000': '262 100% 82%',
    'accent-pro-100': '262 100% 77%',
    'accent-pro-200': '262 80% 68%',
    'accent-pro-900': '262 50% 20%',
    'oncolor-100': '0 0% 100%',
    'oncolor-200': '200 100% 96%',
    'oncolor-300': '205 100% 92%'
  };
  var vars = Object.keys(V).map(function (k) { return '--' + k + ': ' + V[k] + ' !important;'; }).join('\n');

  var css = [
    // :root repetido para ganarle a los temas de Claude sin depender de cómo los nombra
    ':root:root:root, html[data-mode], html[data-theme][data-mode] {',
    vars,
    '  color-scheme: dark !important;',
    '}',
    // fondo con la cuadrícula y el brillo de Life OS
    'html body {',
    '  background-color: #13062b !important;',
    '  background-image:',
    '    radial-gradient(1200px 600px at 85% -10%, rgba(255, 79, 154, .16), transparent 60%),',
    '    radial-gradient(900px 600px at -10% 110%, rgba(0, 229, 255, .14), transparent 60%),',
    '    linear-gradient(rgba(0, 229, 255, .05) 1px, transparent 1px),',
    '    linear-gradient(90deg, rgba(0, 229, 255, .05) 1px, transparent 1px) !important;',
    '  background-size: auto, auto, 32px 32px, 32px 32px !important;',
    '  background-attachment: fixed !important;',
    '}',
    // letras de Life OS (si no se pueden cargar, queda la del sistema)
    'html body, html body :is(p, li, h1, h2, h3, h4, span, div, button, input, textarea, a, label, [contenteditable]):not(code, pre, pre *, code *, kbd, samp, .font-mono, .font-mono *) {',
    "  font-family: 'M PLUS Rounded 1c', 'Space Grotesk', 'Segoe UI', system-ui, sans-serif !important;",
    '}',
    // texto seleccionado, cursor y barras de desplazamiento
    'html ::selection { background: rgba(0, 229, 255, .32); color: #fff; }',
    'html textarea, html [contenteditable] { caret-color: #00e5ff; }',
    'html * { scrollbar-color: rgba(0, 229, 255, .35) transparent; }',
    'html :focus-visible { outline-color: #00e5ff !important; }',
    // el cuadro donde escribes, con el borde neón de las tarjetas de Life OS
    'html fieldset:has(textarea, [contenteditable]), html form:has(textarea, [contenteditable]) > div:first-child {',
    '  box-shadow: 0 0 0 1px rgba(0, 229, 255, .45), 0 0 22px rgba(0, 229, 255, .12) !important;',
    '}'
  ].join('\n');

  function poner() {
    try {
      var hoja = new CSSStyleSheet();
      hoja.replaceSync(css);
      hoja.disabled = window.__lifeosPiel === false;
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat([hoja]);
      // La bandeja la prende y apaga sin recargar.
      window.__lifeosPielPoner = function (si) { hoja.disabled = !si; };
    } catch (_) { /* navegador viejo: sin piel */ }
    // Letras: se piden a Google Fonts; si la página no lo permite, no pasa nada.
    try {
      var l = document.createElement('link');
      l.rel = 'stylesheet';
      l.href = 'https://fonts.googleapis.com/css2?family=M+PLUS+Rounded+1c:wght@400;500;700&family=Space+Grotesk:wght@400;500;600&display=swap';
      (document.head || document.documentElement).appendChild(l);
    } catch (_) { /* nada */ }
  }
  if (document.documentElement) poner();
  else document.addEventListener('readystatechange', function una() {
    if (!document.documentElement) return;
    document.removeEventListener('readystatechange', una);
    poner();
  });
})();
