/* Diagnóstico de la piel (solo apariencia): qué colores define claude.ai y si la piel quedó puesta.
 * No lee textos de la página ni conversaciones: solo nombres de variables de color, atributos de <html> y clases. */
(function () {
  var nombres = {};
  try {
    for (var i = 0; i < document.styleSheets.length; i++) {
      var reglas; try { reglas = document.styleSheets[i].cssRules; } catch (_) { continue; }
      for (var j = 0; j < reglas.length; j++) {
        var r = reglas[j];
        var lista = [r].concat(r.cssRules ? Array.prototype.slice.call(r.cssRules) : []);
        for (var k = 0; k < lista.length; k++) {
          var x = lista[k];
          if (!x.style || !x.selectorText || !/(:root|html|\[data-(mode|theme))/.test(x.selectorText)) continue;
          (x.style.cssText.match(/--[\w-]+(?=\s*:)/g) || []).forEach(function (n) { nombres[n] = 1; });
        }
      }
    }
  } catch (_) { /* nada */ }
  var claves = Object.keys(nombres);
  var cs = getComputedStyle(document.documentElement);
  var muestra = {};
  ['--bg-100', '--bg-000', '--text-000', '--accent-main-100', '--background', '--foreground'].forEach(function (n) { muestra[n] = cs.getPropertyValue(n).trim().slice(0, 30); });
  var el = document.elementFromPoint(innerWidth / 2, innerHeight / 2), fondo = '';
  while (el && el !== document.documentElement) {
    var b = getComputedStyle(el).backgroundColor;
    if (b && b !== 'rgba(0, 0, 0, 0)' && b !== 'transparent') { fondo = b + ' ' + String(el.className && el.className.baseVal !== undefined ? el.className.baseVal : el.className).slice(0, 140); break; }
    el = el.parentElement;
  }
  var h = document.documentElement;
  return JSON.stringify({
    tipo: 'piel', url: location.pathname.slice(0, 40), lista: !!window.__lifeosPielLista, cambios: window.__lifeosPielCambios, hojas: (document.adoptedStyleSheets || []).length,
    html: [h.getAttribute('data-theme'), h.getAttribute('data-mode'), String(h.className).slice(0, 80)],
    n: claves.length, vars: claves.slice(0, 70).join(',').slice(0, 700), muestra: muestra, fondo: fondo
  });
})()
