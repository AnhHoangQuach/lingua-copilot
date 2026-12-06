// Entry point: wire views to core events.
import { events } from './api.js';
import { showError } from './dom.js';
import { initTheme } from './theme.js';
import { initCompact } from './views/compact.js';
import { initHistory } from './views/history.js';
import { initSession, isListening, setListening } from './views/session.js';
import { initSettings } from './views/settings.js';
import { initSources } from './views/sources.js';
import { setStatus } from './views/status.js';
import { clearStatus, initQuickAsk, initSuggestionKeys, renderSuggestions, showThinking } from './views/suggestions.js';
import { renderTranscript } from './views/transcript.js';

let lastSnapshot = null;
const rerenderTranscript = () => lastSnapshot && renderTranscript(lastSnapshot, isListening());

const liveOrIdle = () => setStatus(isListening() ? 'live' : 'idle');

async function main() {
  initTheme();
  initSources(showError);
  initSession();
  initCompact();
  initHistory();
  initSuggestionKeys();
  initQuickAsk();

  await events.onTranscript((snap) => { lastSnapshot = snap; renderTranscript(snap, isListening()); });
  await events.onSuggestLoading(() => { showThinking(); setStatus('thinking'); });
  await events.onSuggestResult((r) => {
    showError(null);
    renderSuggestions(r);
    if (!r.partial) liveOrIdle();
    rerenderTranscript();
  });
  await events.onSuggestError((msg) => { clearStatus(); showError(msg); liveOrIdle(); });
  await events.onSessionError((msg) => {
    if (!msg) { showError(null); liveOrIdle(); return; } // the problem cleared
    showError(msg);
    setStatus(/nối lại/.test(msg) ? 'thinking' : 'error', /nối lại/.test(msg) ? 'Đang nối lại' : undefined);
  });
  await events.onSessionState((on) => { if (!on && isListening()) setListening(false); });

  await initSettings();
  liveOrIdle();
}

main().catch(showError);
