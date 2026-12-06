// Start/stop listening, the session timer and the main action buttons.
import { api } from '../api.js';
import { $, showError } from '../dom.js';
import { selectedSources } from './sources.js';
import { setStatus } from './status.js';
import { resetSuggestions } from './suggestions.js';
import { resetTranscriptTimes } from './transcript.js';

let listening = false;
let starting = false;
let startedAt = 0;
let timer = null;

export const isListening = () => listening;

function tick() {
  const secs = Math.floor((Date.now() - startedAt) / 1000);
  const h = Math.floor(secs / 3600);
  const mm = String(Math.floor((secs % 3600) / 60)).padStart(2, '0');
  const ss = String(secs % 60).padStart(2, '0');
  $('sessionTimer').textContent = h ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

export function setListening(on) {
  listening = on;
  document.body.classList.toggle('listening', on);
  setStatus(on ? 'live' : 'idle');
  for (const id of ['btnStart', 'cStart']) {
    const b = $(id);
    b.querySelector('.cta-label').textContent = on ? (id === 'cStart' ? 'Dừng' : 'Dừng nghe') : (id === 'cStart' ? 'Nghe' : 'Bắt đầu nghe');
    b.querySelector('use').setAttribute('href', on ? '#i-stop' : '#i-mic');
    b.classList.toggle('stop', on);
  }
  $('btnSuggest').disabled = !on;
  $('cRegen').disabled = !on;
  clearInterval(timer);
  $('sessionTimer').hidden = !on;
  if (on) {
    startedAt = Date.now();
    tick();
    timer = setInterval(tick, 1000);
  }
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
    setStatus('error');
  } finally {
    starting = false;
    $('btnStart').disabled = false;
  }
}

async function stop() {
  await api.stopSession();
  setListening(false);
}

export const toggleListening = () => (listening ? stop() : start());

export function clearAll() {
  api.clearConversation();
  resetSuggestions();
  resetTranscriptTimes();
}

export function initSession() {
  $('btnStart').addEventListener('click', toggleListening);
  $('cStart').addEventListener('click', toggleListening);
  $('btnSuggest').addEventListener('click', () => api.suggestNow());
  $('cRegen').addEventListener('click', () => api.suggestNow());
  $('btnClear').addEventListener('click', clearAll);
}
