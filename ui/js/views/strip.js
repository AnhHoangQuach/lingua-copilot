// Control strip summary: language pair and which AI writes the replies.
import { $ } from '../dom.js';

const MODEL_NAMES = {
  'claude-opus-5-5': 'Claude Opus 5.5',
  'claude-sonnet-5-5': 'Claude Sonnet 5.5',
  'claude-haiku-5-5': 'Claude Haiku 5.5',
};

export function langPair(s) {
  const from = s.theirLanguages?.length ? s.theirLanguages.map((c) => c.toUpperCase()).join(', ') : 'Tự nhận';
  return { from, to: (s.myLanguage || 'vi').toUpperCase() };
}

function providerName(s) {
  switch (s.provider) {
    case 'openai_compatible': return `Local · ${s.localModel || 'chưa chọn model'}`;
    case 'claude_code': return `Claude Code${s.cliModel ? ' · ' + s.cliModel : ''}`;
    case 'codex': return `Codex${s.cliModel ? ' · ' + s.cliModel : ''}`;
    default: return MODEL_NAMES[s.model] || s.model || 'Claude';
  }
}

export function fillProfiles(sel, s) {
  sel.innerHTML = '';
  sel.append(new Option(s.profiles?.length ? 'Không dùng hồ sơ' : 'Chưa có hồ sơ', ''));
  for (const p of s.profiles || []) sel.append(new Option(p.name, p.name));
  sel.value = s.activeProfile || '';
}

export function renderSummary(s) {
  fillProfiles($('profileQuick'), s);
  const { from, to } = langPair(s);
  $('langFrom').textContent = from;
  $('langTo').textContent = to;
  $('providerReadout').textContent = providerName(s);
  $('providerReadout').title = 'AI gợi ý câu trả lời';
}
