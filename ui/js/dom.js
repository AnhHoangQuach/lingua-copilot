export const $ = (id) => document.getElementById(id);

export function el(tag, cls, text) {
  const n = document.createElement(tag);
  if (cls) n.className = cls;
  if (text !== undefined) n.textContent = text;
  return n;
}

export function errText(e) {
  return typeof e === 'string' ? e : (e && e.message) || String(e);
}

export function showError(msg) {
  const box = $('errorBox');
  box.hidden = !msg;
  box.textContent = msg ? errText(msg) : '';
}
