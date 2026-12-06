// Settings screen: API keys, languages, behaviour.
import { api } from '../api.js';
import { $, errText } from '../dom.js';
import { LANGS } from '../languages.js';
import { clearAll } from './session.js';
import { renderSummary } from './strip.js';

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
    else if (input.name === 'vocabulary') data[input.name] = input.value.split(/[\n,]+/).map((x) => x.trim()).filter(Boolean);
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
    else if (Array.isArray(v)) input.value = v.join(k === 'vocabulary' ? '\n' : ', ');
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

function setView(view) {
  document.body.dataset.view = view;
  $('viewMain').hidden = view !== 'main';
  $('viewSettings').hidden = view !== 'settings';
}

export async function openSettings(section) {
  writeForm($('settingsForm'), await api.getSettings());
  showProviderFields();
  $('saveStatus').textContent = '';
  setView('settings');
  if (typeof section === 'string') $(section)?.scrollIntoView();
  else $('settingsForm').scrollTop = 0;
}

function closeSettings() {
  setView('main');
}

// Highlight the side-nav entry of the section in view.
function initNav() {
  const form = $('settingsForm');
  const links = [...document.querySelectorAll('.side-nav a')];
  let pinnedUntil = 0; // after a click, keep the clicked entry lit while scrolling
  links.forEach((a) => a.addEventListener('click', (e) => {
    e.preventDefault();
    pinnedUntil = Date.now() + 900;
    links.forEach((l) => l.classList.toggle('active', l === a));
    $(a.getAttribute('href').slice(1)).scrollIntoView({ behavior: 'smooth' });
  }));
  form.addEventListener('scroll', () => {
    if (Date.now() < pinnedUntil) return;
    let current = links[0];
    for (const a of links) {
      const sec = $(a.getAttribute('href').slice(1));
      if (sec.offsetTop - form.offsetTop - 40 <= form.scrollTop) current = a;
    }
    if (form.scrollTop + form.clientHeight >= form.scrollHeight - 4) current = links[links.length - 1];
    links.forEach((a) => a.classList.toggle('active', a === current));
  });
}

function initReveal() {
  document.querySelectorAll('.reveal').forEach((b) => b.addEventListener('click', (e) => {
    e.preventDefault();
    const input = b.previousElementSibling;
    const show = input.type === 'password';
    input.type = show ? 'text' : 'password';
    b.textContent = show ? 'Ẩn' : 'Hiện';
  }));
}

export async function initSettings() {
  fillLangSelects();
  initNav();
  initReveal();
  $('btnSettings').addEventListener('click', () => openSettings());
  $('langSummary').addEventListener('click', () => openSettings('s-lang'));
  $('brandHome').addEventListener('click', closeSettings);
  $('btnBack').addEventListener('click', closeSettings);
  $('btnCancel').addEventListener('click', closeSettings);
  $('btnClearAll').addEventListener('click', () => {
    clearAll();
    $('saveStatus').textContent = 'Đã xoá hội thoại.';
  });
  document.querySelectorAll('input[name=provider]').forEach((r) => r.addEventListener('change', showProviderFields));
  $('btnModels').addEventListener('click', loadModels);
  $('btnTry').addEventListener('click', tryProvider);
  $('settingsForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    try {
      const saved = await api.saveSettings(readForm($('settingsForm')));
      renderSummary(saved);
      closeSettings();
    } catch (err) {
      $('saveStatus').textContent = errText(err);
    }
  });
  api.appVersion().then((v) => { $('appVersion').textContent = `v${v} · macOS / Windows / Linux`; }).catch(() => {});
  const s = await api.getSettings();
  renderSummary(s);
  const needsKey = s.provider === 'anthropic' && !s.anthropicKey;
  if (!s.sonioxKey || needsKey) await openSettings(s.sonioxKey ? 's-ai' : 's-speech');
}
