// Bridge to the Rust core. The rest of the UI never touches window.__TAURI__.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

export const api = {
  listSources: () => invoke('list_sources'),
  startSession: (themSource, micSource) => invoke('start_session', { args: { themSource, micSource } }),
  stopSession: () => invoke('stop_session'),
  suggestNow: () => invoke('suggest_now'),
  clearConversation: () => invoke('clear_conversation'),
  copyText: (text) => invoke('copy_text', { text }),
  getSettings: () => invoke('get_settings'),
  saveSettings: (settings) => invoke('save_settings', { settings }),
  listModels: (baseUrl, apiKey) => invoke('list_models', { baseUrl, apiKey }),
  tryProvider: (settings) => invoke('try_provider', { settings }),
  useProfile: (name) => invoke('use_profile', { name }),
  saveProfile: (name) => invoke('save_profile', { name }),
  deleteProfile: (name) => invoke('delete_profile', { name }),
  listCalls: () => invoke('list_calls'),
  loadCall: (id) => invoke('load_call', { id }),
  deleteCall: (id) => invoke('delete_call', { id }),
  summarizeCall: (id) => invoke('summarize_call', { id }),
  exportCall: (id, startedLabel) => invoke('export_call', { id, startedLabel }),
  quickAsk: (text) => invoke('quick_ask', { text }),
  renameSpeaker: (voice, name) => invoke('rename_speaker', { voice, name }),
  setWindowSize: (width, height) => invoke('set_window_size', { width, height }),
  appVersion: () => window.__TAURI__.app.getVersion(),
};

// Events pushed by the core.
export const events = {
  onTranscript: (fn) => listen('transcript', (e) => fn(e.payload)),
  onSuggestLoading: (fn) => listen('suggest-loading', () => fn()),
  onSuggestResult: (fn) => listen('suggest-result', (e) => fn(e.payload)),
  onSuggestError: (fn) => listen('suggest-error', (e) => fn(e.payload)),
  onSessionError: (fn) => listen('session-error', (e) => fn(e.payload)),
  onSessionState: (fn) => listen('session-state', (e) => fn(e.payload)),
};
