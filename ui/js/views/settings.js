// Settings screen: API keys, languages, behaviour.
import { api } from '../api.js';
import { $, errText, showError } from '../dom.js';
import { LANGS } from '../languages.js';

function fillLangSelects() {
  document.querySelectorAll('select.lang').forEach((sel) => {
    sel.innerHTML = '';
    if (sel.classList.contains('lang-auto')) sel.append(new Option('Cùng ngôn ngữ người kia nói', 'auto'));
    for (const [c, n] of LANGS) sel.append(new Option(n, c));
  });
}

function readForm(form) {
  const data = {};
  for (const input of form.elements) {
    if (!input.name) continue;
    if (input.type === 'radio') { if (input.checked) data[input.name] = input.value; }
    else if (input.type === 'checkbox') data[input.name] = input.checked;
    else if (input.name === 'numSuggestions') data[input.name] = Math.max(1, Math.min(5, Number(input.value) || 3));
    else if (input.name === 'theirLanguages') data[input.name] = input.value.split(/[,\s]+/).map((x) => x.trim().toLowerCase()).filter(Boolean);
    else data[input.name] = input.value.trim();
  }
  return data;
}

function writeForm(form, s) {
  for (const [k, v] of Object.entries(s)) {
    const input = form.elements[k];
    if (!input) continue;
    if (input.type === 'checkbox') input.checked = !!v;
    else if (Array.isArray(v)) input.value = v.join(', ');
    else input.value = v;
  }
}

// Show only the fields of the chosen AI provider.
function showProviderFields() {
  const p = $('settingsForm').elements.provider.value;
  document.querySelectorAll('.provider-box').forEach((box) => {
    box.hidden = !box.dataset.provider.split(' ').includes(p);
  });
  $('tryStatus').textContent = '';
}

async function loadModels() {
  const f = $('settingsForm').elements;
  const status = $('tryStatus');
  status.textContent = 'Đang tải danh sách model...';
  try {
    const models = await api.listModels(f.localBaseUrl.value.trim(), f.localApiKey.value.trim());
    const list = $('localModels');
    list.innerHTML = '';
    for (const m of models) list.append(new Option(m, m));
    if (!f.localModel.value && models.length) f.localModel.value = models[0];
    status.textContent = models.length ? `Có ${models.length} model. Bấm vào ô Model để chọn.` : 'Máy chủ chưa có model nào.';
  } catch (e) {
    status.textContent = errText(e);
  }
}

async function tryProvider() {
  const status = $('tryStatus');
  const btn = $('btnTry');
  btn.disabled = true;
  status.textContent = 'Đang thử...';
  const started = performance.now();
  try {
    const r = await api.tryProvider(readForm($('settingsForm')));
    const secs = ((performance.now() - started) / 1000).toFixed(1);
    status.textContent = `Chạy được (${secs} giây). Ví dụ: "${r.suggestions[0]?.reply ?? ''}"`;
  } catch (e) {
    status.textContent = errText(e);
  } finally {
    btn.disabled = false;
  }
}

export async function openSettings() {
  writeForm($('settingsForm'), await api.getSettings());
  showProviderFields();
  $('viewMain').hidden = true;
  $('viewSettings').hidden = false;
}

function closeSettings() {
  $('viewSettings').hidden = true;
  $('viewMain').hidden = false;
}

export async function initSettings() {
  fillLangSelects();
  $('btnSettings').addEventListener('click', openSettings);
  $('btnBack').addEventListener('click', closeSettings);
  document.querySelectorAll('input[name=provider]').forEach((r) => r.addEventListener('change', showProviderFields));
  $('btnModels').addEventListener('click', loadModels);
  $('btnTry').addEventListener('click', tryProvider);
  $('settingsForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    try {
      await api.saveSettings(readForm($('settingsForm')));
      closeSettings();
    } catch (err) {
      showError(err);
    }
  });
  const s = await api.getSettings();
  const needsKey = s.provider === 'anthropic' && !s.anthropicKey;
  if (!s.sonioxKey || needsKey) await openSettings();
}
