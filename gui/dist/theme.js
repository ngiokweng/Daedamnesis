// Apply the retained palette before styles load, including when site storage is blocked.
(() => {
  let theme = 'A';
  try { if (localStorage.getItem('ddm-theme') === 'B') theme = 'B'; } catch {}
  document.documentElement.dataset.theme = theme;
  document.querySelector('meta[name="color-scheme"]').content = theme === 'B' ? 'dark' : 'light';
})();
