// Status pill in the titlebar and in the compact overlay.
import { $ } from '../dom.js';

const LABELS = { idle: 'Chờ', live: 'Đang nghe', thinking: 'Đang nghĩ', error: 'Lỗi' };

export function setStatus(state, text) {
  for (const id of ['statusDot', 'cStatus']) {
    const pill = $(id);
    pill.dataset.state = state;
    let label = text || LABELS[state];
    if (id === 'cStatus' && state !== 'error') label += ` · ${$('langFrom').textContent} → ${$('langTo').textContent}`;
    pill.querySelector('.status-text').textContent = label;
  }
}
