// Suggestion cards. The copy button or Alt+1..5 copies a reply.
import { api } from '../api.js';
import { $, el } from '../dom.js';
import { langLabel } from '../languages.js';
import { showSuggestions } from './compact.js';
import { markAddressed } from './transcript.js';

const EMPTY = 'Gợi ý sẽ hiện ở đây sau khi người kia nói xong.';
const latencies = []; // this session's answer times, for the median

const secs = (ms) => (ms / 1000).toLocaleString('vi-VN', { maximumFractionDigits: 1 });

let firstMs = 0; // time to the first card of the current answer

function timing(ms, partial) {
  if (!ms) return '';
  if (!firstMs) {
    firstMs = ms;
    latencies.push(ms); // the median counts time to the first card
  }
  if (partial) return ` · ${secs(ms)} giây, đang viết thêm...`;
  const sorted = [...latencies].sort((a, b) => a - b);
  const median = sorted[Math.floor(sorted.length / 2)];
  const done = ms - firstMs > 300 ? `, xong sau ${secs(ms)}` : '';
  const med = latencies.length > 2 ? ` · trung vị ${secs(median)} giây` : '';
  return ` · ${secs(firstMs)} giây${done}${med}`;
}

export async function copyReply(text, btn) {
  await api.copyText(text);
  if (!btn) return;
  const label = btn.querySelector('span');
  const prev = label.textContent;
  label.textContent = 'Đã chép';
  btn.closest('.card, .c-card')?.classList.add('copied');
  setTimeout(() => { label.textContent = prev; btn.closest('.card, .c-card')?.classList.remove('copied'); }, 1100);
}

function copyButton(text) {
  const b = el('button', 'btn sm');
  b.type = 'button';
  b.innerHTML = '<svg><use href="#i-copy"/></svg>';
  b.append(el('span', '', 'Chép'));
  b.addEventListener('click', () => copyReply(text, b));
  return b;
}

export function renderSuggestions(result) {
  markAddressed(result.turn_id, result.addressed_to_me, result.addressed_reason);
  if (!result.suggestions.length) {
    // Not meant for the user: keep the previous replies, say why.
    $('suggestStatus').textContent = `· không hỏi bạn${result.addressed_reason ? ': ' + result.addressed_reason : ''}`;
    $('suggestions').classList.add('stale');
    return false;
  }
  $('suggestions').classList.remove('stale');
  const label = !result.turn_id && !result.heard_translation
    ? '· cách nói ý của bạn'
    : result.heard_language ? `· cho câu ${langLabel(result.heard_language)}` : '';
  $('suggestStatus').textContent = label + timing(result.latency_ms, result.partial);
  const box = $('suggestions');
  box.innerHTML = '';
  result.suggestions.forEach((s, i) => {
    const card = el('article', 'card');
    const head = el('header');
    head.append(el('span', 'intent', s.intent || `Gợi ý ${i + 1}`), el('kbd', '', `Alt ${i + 1}`));
    card.append(head, el('div', 'reply', s.reply));
    if (s.pronunciation) card.append(el('div', 'pron', s.pronunciation));
    if (s.meaning) card.append(el('div', 'meaning', s.meaning));
    const foot = el('footer');
    foot.append(copyButton(s.reply));
    card.append(foot);
    box.append(card);
  });
  showSuggestions(result.suggestions);
  return true;
}

export function showThinking() {
  firstMs = 0;
  $('suggestStatus').innerHTML = '';
  $('suggestStatus').append(el('span', 'spinner'), document.createTextNode(' đang nghĩ...'));
}

export function clearStatus() {
  $('suggestStatus').textContent = '';
}

export function resetSuggestions() {
  $('suggestions').innerHTML = '';
  $('suggestions').classList.remove('stale');
  $('suggestions').append(el('p', 'empty', EMPTY));
  clearStatus();
  showSuggestions([]);
}

export function initQuickAsk() {
  $('quickAsk').addEventListener('submit', (e) => {
    e.preventDefault();
    const text = $('quickText').value.trim();
    if (!text) return;
    api.quickAsk(text);
    $('quickText').value = '';
  });
}

export function initSuggestionKeys() {
  document.addEventListener('keydown', (e) => {
    if (e.altKey && /^[1-5]$/.test(e.key)) {
      const btn = document.querySelectorAll('#suggestions .card footer button')[Number(e.key) - 1];
      if (btn) btn.click();
    }
  });
}
