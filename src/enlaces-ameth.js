/* Enlaces del chat de Ameth (claude.ai dentro de la app).
 *
 * Claude abre los enlaces del texto de una forma que no siempre pasa por «pestaña nueva», y en Windows la app los perdía
 * en silencio. Aquí se atrapa el clic antes que Claude: un enlace que no es de Claude se convierte en una navegación
 * normal, la app la ve, la cancela y abre el enlace en el navegador de siempre. Lo mismo con window.open.
 * No lee ni toca lo que escribes: solo mira a dónde apunta el enlace que aprietas.
 */
(function () {
  if (window.__lifeosEnlaces) return;
  window.__lifeosEnlaces = true;
  var PROPIOS = /(^|\.)(claude\.ai|claude\.com|anthropic\.com)$/i;

  function deAfuera(href) {
    try {
      var u = new URL(href, location.href);
      return /^https?:$/.test(u.protocol) && !PROPIOS.test(u.hostname) ? u.href : null;
    } catch (_) {
      return null;
    }
  }

  function enlaceDe(e) {
    var camino = e.composedPath ? e.composedPath() : [e.target];
    for (var i = 0; i < camino.length; i++) {
      var n = camino[i];
      if (n && n.tagName === 'A' && n.href) return n;
    }
    return null;
  }

  function manejar(e) {
    if (e.button > 1) return;
    var a = enlaceDe(e);
    var destino = a && deAfuera(a.href);
    if (!destino) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    location.assign(destino);
  }
  window.addEventListener('click', manejar, true);
  window.addEventListener('auxclick', manejar, true);

  var abrir = window.open;
  window.open = function (url) {
    var destino = url && deAfuera(String(url));
    if (destino) {
      location.assign(destino);
      return null;
    }
    return abrir.apply(window, arguments);
  };
})();
