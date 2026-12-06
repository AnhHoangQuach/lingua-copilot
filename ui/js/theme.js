// Dark/light theme, remembered on this machine.
const KEY = 'lc-theme';

export function applyTheme(mode) {
  document.documentElement.dataset.theme = mode === 'light' ? 'light' : 'dark';
  localStorage.setItem(KEY, document.documentElement.dataset.theme);
  document.querySelectorAll('[data-theme-set]').forEach((b) => b.classList.toggle('on', b.dataset.themeSet === document.documentElement.dataset.theme));
}

export function initTheme() {
  applyTheme(localStorage.getItem(KEY) || 'dark');
  document.querySelectorAll('.theme-toggle').forEach((b) => b.addEventListener('click', () => {
    applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
  }));
  document.querySelectorAll('[data-theme-set]').forEach((b) => b.addEventListener('click', () => applyTheme(b.dataset.themeSet)));
}
