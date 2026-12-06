// Rolling transcript plus the live line of what the other person is saying.
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';

const VISIBLE_TURNS = 12;

export function renderTranscript({ turns, pending }, listening) {
  const box = $('transcript');
  box.innerHTML = '';
  if (!turns.length) box.append(el('p', 'empty', listening ? 'Đang nghe...' : 'Bấm "Bắt đầu nghe" khi cuộc gọi bắt đầu.'));
  for (const t of turns.slice(-VISIBLE_TURNS)) {
    const d = el('div', `turn ${t.speaker}`);
    d.append(el('div', 'who', `${t.speaker === 'them' ? 'Người kia' : 'Tôi'}${t.language ? ' · ' + langLabel(t.language) : ''}`));
    d.append(el('div', 'text', t.text));
    if (t.translation) d.append(el('div', 'tr', t.translation));
    box.append(d);
  }
  box.scrollTop = box.scrollHeight;

  const live = $('liveThem');
  live.hidden = !pending.them;
  live.innerHTML = '';
  if (pending.them) {
    live.append(el('div', '', `… ${pending.them}`));
    if (pending.them_translation) live.append(el('div', 'tr', pending.them_translation));
  }
}
