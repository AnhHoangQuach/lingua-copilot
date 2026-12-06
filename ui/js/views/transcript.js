// Rolling transcript plus the live line of what the other person is saying.
// In group calls each voice gets a colour and a name the user can change.
import { api } from '../api.js';
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';
import { showLatestThem } from './compact.js';

const VISIBLE_TURNS = 30;
const seenAt = new Map(); // turn id -> time it first appeared
const addressed = new Map(); // turn id -> { yes, reason }

const clock = (d) => d.toLocaleTimeString('vi-VN', { hour: '2-digit', minute: '2-digit', second: '2-digit' });

export function resetTranscriptTimes() {
  seenAt.clear();
  addressed.clear();
}

/** Remember whether the AI judged a turn to be meant for the user. */
export function markAddressed(turnId, yes, reason) {
  if (turnId) addressed.set(turnId, { yes, reason });
}

export function speakerLabel(voice, name) {
  return name || (voice ? `Người ${voice}` : 'Người kia');
}

function startRename(nameEl, voice) {
  const input = el('input', 'rename');
  input.value = nameEl.dataset.name || '';
  input.placeholder = `Tên Người ${voice}`;
  nameEl.replaceWith(input);
  input.focus();
  let done = false;
  const finish = (save) => {
    if (done) return;
    done = true;
    if (save) api.renameSpeaker(voice, input.value.trim());
    input.replaceWith(nameEl);
  };
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') finish(true);
    if (e.key === 'Escape') { e.stopPropagation(); finish(false); }
  });
  input.addEventListener('blur', () => finish(true));
}

function header(t, time, live) {
  const who = el('div', 'who');
  const name = el('b');
  if (t.speaker === 'me') {
    name.textContent = 'Tôi';
  } else {
    const label = el('span', t.voice ? 'voice-name' : '', speakerLabel(t.voice, t.name));
    if (t.voice) {
      label.dataset.name = t.name || '';
      label.title = 'Bấm để đặt tên người này';
      label.addEventListener('click', () => startRename(label, t.voice));
    }
    name.append(label);
  }
  if (t.language) name.append(document.createTextNode(` · ${langLabel(t.language)}`));
  if (live) name.append(el('span', 'live-tag', 'LIVE'));
  const mark = addressed.get(t.id);
  if (mark?.yes) {
    const tag = el('span', 'ask-tag', 'Hỏi bạn');
    tag.title = mark.reason || '';
    name.append(tag);
  }
  who.append(name, el('time', '', time));
  return who;
}

function voiceClass(t) {
  return t.voice ? ` v${((Number(t.voice) || 1) - 1) % 6 + 1}` : '';
}

export function renderTranscript({ turns, pending }, listening) {
  const box = $('transcript');
  const nearBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 60;
  // Keep an open rename box alive while transcripts stream in.
  if (box.querySelector('input.rename')) return;
  box.innerHTML = '';
  if (!turns.length) box.append(el('p', 'empty', listening ? 'Đang nghe... Lời người kia sẽ hiện ở đây.' : 'Bấm "Bắt đầu nghe" khi cuộc gọi bắt đầu.'));
  for (const t of turns.slice(-VISIBLE_TURNS)) {
    if (!seenAt.has(t.id)) seenAt.set(t.id, clock(new Date()));
    const mark = addressed.get(t.id);
    const d = el('article', `turn ${t.speaker}${voiceClass(t)}${mark?.yes ? ' asked' : ''}`);
    d.append(header(t, seenAt.get(t.id)));
    d.append(el('div', 'text', t.text));
    if (t.translation) d.append(el('div', 'tr', t.translation));
    box.append(d);
  }
  if (nearBottom) box.scrollTop = box.scrollHeight;

  const live = $('liveThem');
  live.hidden = !pending.them;
  live.innerHTML = '';
  const pendingTurn = { speaker: 'them', voice: pending.them_voice, name: pending.them_name };
  live.className = `turn them live${voiceClass(pendingTurn)}`;
  if (pending.them) {
    live.append(header(pendingTurn, clock(new Date()), true));
    live.append(el('div', 'text', pending.them));
    if (pending.them_translation) live.append(el('div', 'tr', pending.them_translation));
  }

  const lastThem = [...turns].reverse().find((t) => t.speaker === 'them');
  showLatestThem(
    pending.them
      ? { text: pending.them, translation: pending.them_translation, who: speakerLabel(pending.them_voice, pending.them_name), live: true }
      : lastThem && { text: lastThem.text, translation: lastThem.translation, language: lastThem.language, time: seenAt.get(lastThem.id), who: speakerLabel(lastThem.voice, lastThem.name) },
  );
}
