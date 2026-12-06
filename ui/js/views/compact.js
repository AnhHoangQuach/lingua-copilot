// Compact floating overlay: latest line from the other person and one
// suggestion at a time, in a small always-on-top window (S, M or L).
import { api } from '../api.js';
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';
import { copyReply } from './suggestions.js';

const SIZES = { s: [380, 300], m: [460, 380], l: [560, 470] };
const KEY = 'lc-compact-size';
let full = null; // window size before entering compact mode
let items = [];
let index = 0;
let prevView = 'main';

export function showLatestThem(t) {
  const box = $('cThem');
  box.innerHTML = '';
  if (!t) { box.append(el('p', 'empty', 'Câu mới nhất của người kia sẽ hiện ở đây.')); return; }
  const who = el('div', 'who');
  who.append(el('span', '', `${t.who || 'Người kia'}${t.language ? ' · ' + langLabel(t.language) : ''}${t.live ? ' · đang nói' : ''}`), el('span', 'mono', t.time || ''));
  box.append(who, el('div', 'text', t.text));
  if (t.translation) box.append(el('div', 'tr', t.translation));
}

function renderCard() {
  const s = items[index];
  $('cCount').textContent = items.length ? `${index + 1}/${items.length}` : '0/0';
  $('cPrev').disabled = index <= 0;
  $('cNext').disabled = index >= items.length - 1;
  $('cCopy').disabled = !s;
  $('cIntent').textContent = s?.intent || 'Gợi ý trả lời';
  $('cReply').textContent = s ? s.reply : 'Chưa có gợi ý.';
  $('cReply').classList.toggle('muted', !s);
  $('cMeaning').textContent = s?.meaning || '';
}

export function showSuggestions(list) {
  items = list || [];
  index = 0;
  renderCard();
}

function markSize(size) {
  document.body.dataset.size = size;
  document.querySelectorAll('.compact .seg button').forEach((b) => b.classList.toggle('on', b.dataset.size === size));
}

async function setSize(size) {
  localStorage.setItem(KEY, size);
  markSize(size);
  const [w, h] = SIZES[size];
  await api.setWindowSize(w, h).catch(() => {});
}

export async function enterCompact() {
  if (document.body.dataset.view === 'compact') return;
  full = [window.innerWidth, window.innerHeight];
  prevView = document.body.dataset.view;
  document.body.dataset.view = 'compact';
  for (const id of ['viewMain', 'viewSettings']) $(id).hidden = true;
  $('viewCompact').hidden = false;
  await setSize(localStorage.getItem(KEY) || 'm');
}

export async function exitCompact() {
  if (document.body.dataset.view !== 'compact') return;
  document.body.dataset.view = prevView === 'settings' ? 'main' : prevView;
  $('viewCompact').hidden = true;
  $('viewMain').hidden = false;
  if (full) await api.setWindowSize(full[0], full[1]).catch(() => {});
}

export function initCompact() {
  markSize(localStorage.getItem(KEY) || 'm');
  $('btnCompact').addEventListener('click', enterCompact);
  $('btnExpand').addEventListener('click', exitCompact);
  document.querySelectorAll('.compact .seg button').forEach((b) => b.addEventListener('click', () => setSize(b.dataset.size)));
  $('cPrev').addEventListener('click', () => { index = Math.max(0, index - 1); renderCard(); });
  $('cNext').addEventListener('click', () => { index = Math.min(items.length - 1, index + 1); renderCard(); });
  $('cCopy').addEventListener('click', () => items[index] && copyReply(items[index].reply, $('cCopy')));
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape') exitCompact(); });
  renderCard();
}
