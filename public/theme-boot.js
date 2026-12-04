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
    for (var i = 0; i < tokens.length; i++) {
      var pair = tokens[i];
      if (!Array.isArray(pair) || typeof pair[0] !== 'string' || typeof pair[1] !== 'string') continue;
      if (NAME.test(pair[0]) && pair[1].length <= 64 && VALUE.test(pair[1])) html.style.setProperty('--' + pair[0], pair[1]);
    }
    if (typeof t.bg === 'string' && t.bg.length <= 64 && VALUE.test(t.bg)) html.style.backgroundColor = t.bg;
  } catch (e) {
  }
})();
