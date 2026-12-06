export const LANGS = [
  ['vi', 'Tiếng Việt'], ['en', 'English'], ['ja', '日本語'], ['ko', '한국어'], ['zh', '中文'],
  ['fr', 'Français'], ['de', 'Deutsch'], ['es', 'Español'], ['pt', 'Português'], ['it', 'Italiano'],
  ['ru', 'Русский'], ['th', 'ไทย'], ['id', 'Bahasa Indonesia'], ['hi', 'हिन्दी'], ['nl', 'Nederlands'],
];

export function langLabel(code) {
  if (!code) return '';
  const base = code.toLowerCase().split('-')[0];
  const hit = LANGS.find(([c]) => c === base);
  return hit ? hit[1] : code;
}
