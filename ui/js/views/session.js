// Start/stop listening and the main action buttons.
import { api } from '../api.js';
import { $, showError } from '../dom.js';
import { selectedSources } from './sources.js';
import { resetSuggestions } from './suggestions.js';

let listening = false;
let starting = false;

export const isListening = () => listening;

export function setListening(on) {
  listening = on;
  $('statusDot').classList.toggle('on', on);
  $('statusDot').querySelector('.status-text').textContent = on ? 'Đang nghe' : 'Chờ';
  const b = $('btnStart');
  b.querySelector('.cta-label').textContent = on ? 'Dừng nghe' : 'Bắt đầu nghe';
  b.classList.toggle('stop', on);
  $('btnSuggest').disabled = !on;
  $('setupPanel').hidden = on;
}

async function start() {
  if (starting) return;
  starting = true;
  showError(null);
  $('btnStart').disabled = true;
  try {
    const { them, mic } = selectedSources();
    await api.startSession(them, mic);
    setListening(true);
  } catch (e) {
    showError(e);
    setListening(false);
  } finally {
    starting = false;
    $('btnStart').disabled = false;
  }
}

async function stop() {
  await api.stopSession();
  setListening(false);
}

export function initSession() {
  $('btnStart').addEventListener('click', () => (listening ? stop() : start()));
  $('btnSuggest').addEventListener('click', () => api.suggestNow());
  $('btnClear').addEventListener('click', () => { api.clearConversation(); resetSuggestions(); });
}
