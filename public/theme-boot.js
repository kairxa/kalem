(function () {
  try {
    var NAME = /^[a-z0-9-]{1,32}$/;
    var VALUE = /^(#[0-9a-f]{3,8}|(rgb|hsl|oklch)\([0-9.,%\/ ]+\)|[0-9.]+px)$/i;
    var ID = /^[a-z0-9][a-z0-9-]{0,39}$/;
    var cache = JSON.parse(localStorage.getItem('kalem.theme.v1') || 'null');
    if (!cache || cache.v !== 1) return;
    var light = window.matchMedia && window.matchMedia('(prefers-color-scheme: light)').matches;
    var t = cache.follow ? (light ? cache.light : cache.dark) : cache.fixed;
    if (!t || typeof t.id !== 'string' || !ID.test(t.id) || (t.base !== 'dark' && t.base !== 'light')) return;
    var html = document.documentElement;
    html.setAttribute('data-theme', t.base);
    html.setAttribute('data-theme-id', t.id);
    html.style.colorScheme = t.base;
    var tokens = Array.isArray(t.tokens) ? t.tokens : [];
    var rail = '';
    for (var i = 0; i < tokens.length; i++) {
      var pair = tokens[i];
      if (!Array.isArray(pair) || typeof pair[0] !== 'string' || typeof pair[1] !== 'string') continue;
      if (NAME.test(pair[0]) && pair[1].length <= 64 && VALUE.test(pair[1])) {
        html.style.setProperty('--' + pair[0], pair[1]);
        if (pair[0] === 'bg-rail') rail = pair[1];
      }
    }
    var bg = typeof t.bg === 'string' && t.bg.length <= 64 && VALUE.test(t.bg) ? t.bg : '';
    if (bg) html.style.backgroundColor = bg;
    if (!rail) rail = t.base === 'light' ? 'oklch(0.93 0.014 80)' : 'oklch(0.138 0.005 70)';
    var bridge = window.KalemAndroidChrome;
    if (bridge && typeof bridge.postMessage === 'function') {
      var fallback = t.base === 'light' ? [241, 236, 225] : [16, 15, 13];
      var sample = function (raw) {
        if (!raw) return null;
        var c = document.createElement('canvas');
        c.width = 1;
        c.height = 1;
        var ctx = c.getContext && c.getContext('2d');
        if (!ctx) return null;
        ctx.clearRect(0, 0, 1, 1);
        ctx.fillStyle = 'rgba(0, 0, 0, 0)';
        ctx.fillStyle = raw;
        ctx.fillRect(0, 0, 1, 1);
        var d = ctx.getImageData(0, 0, 1, 1).data;
        return d[3] === 0 ? null : [d[0], d[1], d[2], d[3]];
      };
      var over = function (fg, b) {
        if (fg[3] === 255) return [fg[0], fg[1], fg[2]];
        var a = fg[3] / 255;
        return [
          Math.round(fg[0] * a + b[0] * (1 - a)),
          Math.round(fg[1] * a + b[1] * (1 - a)),
          Math.round(fg[2] * a + b[2] * (1 - a)),
        ];
      };
      var bgRgba = sample(bg);
      var backdrop = bgRgba ? over(bgRgba, fallback) : fallback;
      var railRgba = sample(rail);
      var rgb = railRgba ? over(railRgba, backdrop) : backdrop;
      var lin = function (v) {
        var s = v / 255;
        return s <= 0.04045 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
      };
      var lightIcons = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]) > 0.1791;
      var argb = ((255 << 24) | (rgb[0] << 16) | (rgb[1] << 8) | rgb[2]) | 0;
      bridge.postMessage(JSON.stringify({ argb: argb, lightIcons: lightIcons }));
    }
  } catch (e) {
  }
})();
