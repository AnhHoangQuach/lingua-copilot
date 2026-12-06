// Suggestion cards. Click or Alt+1..5 copies a reply.
import { api } from '../api.js';
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';

export function renderSuggestions(result) {
  $('suggestStatus').textContent = result.heard_language ? `· trả lời cho câu ${langLabel(result.heard_language)}` : '';
  const box = $('suggestions');
  box.innerHTML = '';
  result.suggestions.forEach((s, i) => {
    const card = el('div', 'card');
    card.title = `Bấm để sao chép (Alt+${i + 1})`;
    card.append(el('div', 'intent', `${i + 1}. ${s.intent}`));
    card.append(el('div', 'reply', s.reply));
    if (s.pronunciation) card.append(el('div', 'pron', s.pronunciation));
    card.append(el('div', 'meaning', s.meaning));
    card.addEventListener('click', async () => {
      await api.copyText(s.reply);
      card.classList.add('copied');
      setTimeout(() => card.classList.remove('copied'), 900);
    });
    box.append(card);
  });
}

export function showThinking() {
  $('suggestStatus').innerHTML = '';
  $('suggestStatus').append(el('span', 'spinner'), document.createTextNode(' đang nghĩ...'));
}

export function clearStatus() {
  $('suggestStatus').textContent = '';
}

export function resetSuggestions() {
  $('suggestions').innerHTML = '';
  $('suggestions').append(el('p', 'empty', 'Gợi ý sẽ hiện ở đây sau khi người kia nói xong.'));
  clearStatus();
}

export function initSuggestionKeys() {
  document.addEventListener('keydown', (e) => {
    if (e.altKey && /^[1-5]$/.test(e.key)) {
      const card = document.querySelectorAll('#suggestions .card')[Number(e.key) - 1];
      if (card) card.click();
    }
  });
}
