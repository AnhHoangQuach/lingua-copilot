// Rolling transcript plus the live line of what the other person is saying.
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';
import { showLatestThem } from './compact.js';

const VISIBLE_TURNS = 30;
const seenAt = new Map(); // turn id -> time it first appeared

const clock = (d) => d.toLocaleTimeString('vi-VN', { hour: '2-digit', minute: '2-digit', second: '2-digit' });

export function resetTranscriptTimes() {
  seenAt.clear();
}

function header(speaker, language, time, live) {
  const who = el('div', 'who');
  const name = el('b', '', `${speaker === 'them' ? 'Người kia' : 'Tôi'}${language ? ' · ' + langLabel(language) : ''}`);
  if (live) name.append(el('span', 'live-tag', 'LIVE'));
  who.append(name, el('time', '', time));
  return who;
}

export function renderTranscript({ turns, pending }, listening) {
  const box = $('transcript');
  const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  box.innerHTML = '';
  if (!turns.length) box.append(el('p', 'empty', listening ? 'Đang nghe... Lời người kia sẽ hiện ở đây.' : 'Bấm "Bắt đầu nghe" khi cuộc gọi bắt đầu.'));
  for (const t of turns.slice(-VISIBLE_TURNS)) {
    if (!seenAt.has(t.id)) seenAt.set(t.id, clock(new Date()));
    const d = el('article', `turn ${t.speaker}`);
    d.append(header(t.speaker, t.language, seenAt.get(t.id)));
    d.append(el('div', 'text', t.text));
    if (t.translation) d.append(el('div', 'tr', t.translation));
    box.append(d);
  }
  if (nearBottom) box.scrollTop = box.scrollHeight;

  const live = $('liveThem');
  live.hidden = !pending.them;
  live.innerHTML = '';
  if (pending.them) {
    live.append(header('them', null, clock(new Date()), true));
    live.append(el('div', 'text', pending.them));
    if (pending.them_translation) live.append(el('div', 'tr', pending.them_translation));
  }

  const lastThem = [...turns].reverse().find((t) => t.speaker === 'them');
  showLatestThem(
    pending.them
      ? { text: pending.them, translation: pending.them_translation, live: true }
      : lastThem && { text: lastThem.text, translation: lastThem.translation, language: lastThem.language, time: seenAt.get(lastThem.id) },
  );
}
