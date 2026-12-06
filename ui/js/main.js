// Entry point: wire views to core events.
import { events } from './api.js';
import { showError } from './dom.js';
import { initSession, isListening, setListening } from './views/session.js';
import { initSettings } from './views/settings.js';
import { initSources } from './views/sources.js';
import { clearStatus, initSuggestionKeys, renderSuggestions, showThinking } from './views/suggestions.js';
import { renderTranscript } from './views/transcript.js';

async function main() {
  initSources(showError);
  initSession();
  initSuggestionKeys();

  await events.onTranscript((snap) => renderTranscript(snap, isListening()));
  await events.onSuggestLoading(showThinking);
  await events.onSuggestResult((r) => { showError(null); renderSuggestions(r); });
  await events.onSuggestError((msg) => { clearStatus(); showError(msg); });
  await events.onSessionError(showError);
  await events.onSessionState((on) => { if (!on && isListening()) setListening(false); });

  await initSettings();
}

main().catch(showError);
