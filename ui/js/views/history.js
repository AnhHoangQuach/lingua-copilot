// Past calls: list, transcript, AI summary, export to Markdown, delete.
import { api } from '../api.js';
import { $, el, errText } from '../dom.js';

let selected = null;

const when = (ms) => new Date(ms).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
const minutes = (a, b) => Math.max(1, Math.round((b - a) / 60000));

function showList(items) {
  const list = $('callList');
  list.innerHTML = '';
  if (!items.length) {
    const p = el('p', 'empty', 'Chưa có cuộc gọi nào được lưu. ');
    const link = el('a', '', 'Bật lưu lịch sử trong Cài đặt');
    link.href = '#';
    link.addEventListener('click', (e) => { e.preventDefault(); document.dispatchEvent(new CustomEvent('open-settings', { detail: 's-privacy' })); });
    p.append(link);
    list.append(p);
    $('callDetail').innerHTML = '';
    return;
  }
  for (const c of items) {
    const a = el('a');
    a.href = '#';
    a.classList.toggle('active', c.id === selected);
    a.append(el('span', '', c.title), el('small', '', `${when(c.startedAt)} · ${minutes(c.startedAt, c.endedAt)} phút · ${c.turns} lượt${c.hasSummary ? ' · có tóm tắt' : ''}`));
    a.addEventListener('click', (e) => { e.preventDefault(); openCall(c.id); });
    list.append(a);
  }
}

function button(label, icon, cls, onClick) {
  const b = el('button', `btn ${cls}`);
  b.type = 'button';
  b.innerHTML = `<svg><use href="#${icon}"/></svg>`;
  b.append(el('span', '', label));
  b.addEventListener('click', () => onClick(b));
  return b;
}

function showCall(r) {
  const box = $('callDetail');
  box.innerHTML = '';
  const head = el('div', 'history-head');
  const titles = el('div');
  titles.append(el('h1', '', r.summary?.title || r.profile || 'Cuộc gọi'), el('p', 'muted', `${when(r.startedAt)} · ${minutes(r.startedAt, r.endedAt)} phút`));
  const actions = el('div', 'history-actions');
  const status = el('span', 'hint');
  actions.append(
    button(r.summary ? 'Tóm tắt lại' : 'Tóm tắt bằng AI', 'i-spark', 'primary', async (b) => {
      b.disabled = true;
      status.textContent = 'AI đang đọc lại cuộc gọi...';
      try { showCall(await api.summarizeCall(r.id)); refresh(); } catch (e) { status.textContent = errText(e); b.disabled = false; }
    }),
    button('Xuất Markdown', 'i-download', '', async () => {
      try { status.textContent = `Đã lưu vào ${await api.exportCall(r.id, when(r.startedAt))}`; } catch (e) { status.textContent = errText(e); }
    }),
    button('Xoá', 'i-trash', 'danger', async () => {
      await api.deleteCall(r.id);
      selected = null;
      $('callDetail').innerHTML = '';
      refresh();
    }),
  );
  head.append(titles, actions);
  box.append(head, status);

  if (r.summary) {
    const sum = el('section', 'card-section summary-box');
    sum.append(el('h2', '', 'Tóm tắt'), el('p', '', r.summary.summary));
    if (r.summary.action_items?.length) {
      sum.append(el('h2', '', 'Việc cần làm'));
      const ul = el('ul');
      for (const a of r.summary.action_items) ul.append(el('li', '', a));
      sum.append(ul);
    }
    box.append(sum);
  }

  const turns = el('div', 'history-turns');
  for (const t of r.turns) {
    const d = el('article', `turn ${t.speaker}`);
    const who = el('div', 'who');
    who.append(el('b', '', t.who));
    d.append(who, el('div', 'text', t.text));
    if (t.translation) d.append(el('div', 'tr', t.translation));
    turns.append(d);
  }
  box.append(turns);
}

async function openCall(id) {
  selected = id;
  document.querySelectorAll('#callList a').forEach((a) => a.classList.remove('active'));
  try { showCall(await api.loadCall(id)); } catch (e) { $('callDetail').textContent = errText(e); }
  refresh();
}

async function refresh() {
  showList(await api.listCalls());
}

export async function openHistory() {
  document.body.dataset.view = 'history';
  for (const id of ['viewMain', 'viewSettings', 'viewCompact']) $(id).hidden = true;
  $('viewHistory').hidden = false;
  $('crumb').textContent = '/ Lịch sử cuộc gọi';
  const items = await api.listCalls();
  showList(items);
  if (!selected && items.length) openCall(items[0].id);
}

export function initHistory() {
  $('btnHistory').addEventListener('click', openHistory);
}
