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
    // la cuadrícula y el brillo encima de todo (muy suave y sin tapar clics), porque Claude pinta fondos sólidos
    'html body::after { content: ""; position: fixed; inset: 0; pointer-events: none; z-index: 2147483000;',
    '  background-image: radial-gradient(900px 500px at 100% 0%, rgba(255, 79, 154, .07), transparent 60%),',
    '    radial-gradient(800px 500px at 0% 100%, rgba(0, 229, 255, .06), transparent 60%),',
    '    linear-gradient(rgba(0, 229, 255, .035) 1px, transparent 1px), linear-gradient(90deg, rgba(0, 229, 255, .035) 1px, transparent 1px);',
    '  background-size: auto, auto, 32px 32px, 32px 32px; }',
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

  // ---- Diseño nuevo de Claude (2026, «cds»): sus colores tienen otros nombres. En vez de adivinarlos, se leen
  // todas las variables de color que aplican a <html> y se pasan a la paleta de Life OS según cómo son:
  // grises oscuros (fondos) → morados oscuros; claros (textos) → blanco celeste; naranjos (marca) → rosado;
  // azules → cian. Rojos y verdes (errores, éxito) se dejan. Se respeta la transparencia de cada uno.
  var lienzo = null, ctx = null, sonda = null;
  function rgba(valor) {
    if (!ctx) {
      lienzo = document.createElement('canvas'); lienzo.width = lienzo.height = 1;
      ctx = lienzo.getContext('2d', { willReadFrequently: true });
    }
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = '#010203';
    ctx.fillStyle = valor;
    if (ctx.fillStyle === '#010203' && !/^#010203$/i.test(valor)) return null;   // no es un color
    ctx.fillRect(0, 0, 1, 1);
    var d = ctx.getImageData(0, 0, 1, 1).data;
    return [d[0], d[1], d[2], d[3] / 255];
  }
  function hsl(r, g, b) {
    r /= 255; g /= 255; b /= 255;
    var max = Math.max(r, g, b), min = Math.min(r, g, b), l = (max + min) / 2, h = 0, s = 0;
    if (max !== min) {
      var d = max - min; s = l > .5 ? d / (2 - max - min) : d / (max + min);
      h = max === r ? (g - b) / d + (g < b ? 6 : 0) : max === g ? (b - r) / d + 2 : (r - g) / d + 4; h *= 60;
    }
    return [h, s, l];
  }
  function nuevo(c) {
    var t = hsl(c[0], c[1], c[2]), h = t[0], s = t[1], l = t[2], a = +c[3].toFixed(3);
    var croma = s * (1 - Math.abs(2 * l - 1));
    var H, S, L;
    if (croma < .12) {
      if (l < .5) { H = 262; S = 72; L = Math.round((.045 + l * .85) * 100); }       // fondos
      else { H = 205; S = l > .9 ? 100 : 70; L = Math.round(l * 100); }               // textos
    } else if (h >= 12 && h < 60) { H = 334; S = 100; L = Math.max(58, Math.min(72, Math.round(l * 100))); }  // marca → rosado
    else if (h >= 180 && h < 265) { H = 186; S = 100; L = Math.max(45, Math.min(70, Math.round(l * 100))); }  // azules → cian
    else if (h >= 265 && h < 320) { H = 262; S = 100; L = Math.round(l * 100); }      // morados
    else return null;                                                                // rojos, verdes, amarillos: igual
    return 'hsl(' + H + ' ' + S + '% ' + L + '% / ' + a + ')';
  }
  var NO_TOCAR = /code|syntax|hljs|shiki|prism|token|diff|chart|danger|error|warning|success|green|red|yellow/i;
  var LETRA = "'M PLUS Rounded 1c', 'Space Grotesk', 'Segoe UI', system-ui, sans-serif";
  var hojaCds = null;
  function recolorear() {
    if (!hojaCds) return;
    hojaCds.disabled = true;   // leer los colores originales de Claude, no los ya cambiados
    var raiz = document.documentElement, nombres = {};
    for (var i = 0; i < document.styleSheets.length; i++) {
      var reglas; try { reglas = document.styleSheets[i].cssRules; } catch (_) { continue; }
      (function recorrer(lista) {
        for (var j = 0; j < lista.length; j++) {
          var r = lista[j];
          if (r.cssRules && r.cssRules.length) recorrer(r.cssRules);
          if (!r.style || !r.selectorText) continue;
          var aplica = false; try { aplica = raiz.matches(r.selectorText.replace(/::?[\w-]+(\([^)]*\))?$/g, '') || '*'); } catch (_) { aplica = false; }
          if (!aplica) continue;
          (r.style.cssText.match(/--[\w-]+(?=\s*:)/g) || []).forEach(function (n) { nombres[n] = 1; });
        }
      })(reglas);
    }
    var cs = getComputedStyle(raiz), lineas = [];
    Object.keys(nombres).forEach(function (n) {
      if (/^--(font|cds-font|default-font)/.test(n)) {
        if (/sans|serif|ui|system|anthropic|default|voice/.test(n) && !/mono|code|weight|wght|size/.test(n)) lineas.push(n + ': ' + LETRA + ' !important;');
        return;
      }
      if (NO_TOCAR.test(n)) return;
      var v = cs.getPropertyValue(n).trim();
      if (!v || v.length > 60 || /var\(|gradient|url\(|,.*,.*,.*,/.test(v) && !/^(rgb|hsl|oklch|oklab|lab|lch|color)\(/.test(v)) return;
      var c = rgba(v); if (!c) return;
      var x = nuevo(c); if (x) lineas.push(n + ': ' + x + ' !important;');
    });
    try { hojaCds.replaceSync(':root:root:root, html.cds-root, html[data-mode] {\n' + lineas.join('\n') + '\n}'); } catch (_) { /* nada */ }
    hojaCds.disabled = window.__lifeosPiel === false;
    window.__lifeosPielCambios = lineas.length;
  }
  var espera = null;
  function pronto() { clearTimeout(espera); espera = setTimeout(recolorear, 250); }

  function poner() {
    try {
      var hoja = new CSSStyleSheet();
      hoja.replaceSync(css);
      hoja.disabled = window.__lifeosPiel === false;
      hojaCds = new CSSStyleSheet();
      document.adoptedStyleSheets = document.adoptedStyleSheets.concat([hojaCds, hoja]);
      // La bandeja la prende y apaga sin recargar.
      window.__lifeosPielPoner = function (si) { hoja.disabled = !si; hojaCds.disabled = !si; };
      // Claude carga sus estilos de a poco y puede cambiar de modo claro/oscuro: se recalcula cuando pasa.
      document.addEventListener('DOMContentLoaded', pronto);
      addEventListener('load', pronto);
      setTimeout(pronto, 2500);
      new MutationObserver(pronto).observe(document.documentElement, { attributes: true, attributeFilter: ['data-mode', 'data-theme', 'class'] });
      new MutationObserver(function (cambios) {
        for (var i = 0; i < cambios.length; i++) {
          var c = cambios[i];
          for (var j = 0; j < c.addedNodes.length; j++) {
            var n = c.addedNodes[j];
            if (n.nodeName === 'LINK' || n.nodeName === 'STYLE') { n.addEventListener && n.addEventListener('load', pronto); pronto(); return; }
          }
        }
      }).observe(document.documentElement, { childList: true, subtree: true });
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
