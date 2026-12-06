// Audio source pickers (whom to listen to, which mic).
import { api } from '../api.js';
import { $ } from '../dom.js';

const PLATFORM_HINTS = {
  macos: 'macOS 14.2+: lần đầu sẽ hỏi quyền thu âm thanh hệ thống. Chọn "Chỉ ứng dụng" để chỉ nghe Zoom/Meet.',
  windows: 'Thu mọi âm thanh phát ra loa/tai nghe, hoặc chỉ riêng ứng dụng gọi video.',
  linux: 'Cần PipeWire 0.3.65+ hoặc PulseAudio 15+. Chọn "Chỉ ứng dụng" để chỉ nghe trình duyệt/Zoom.',
};

function fill(sel, items, keep) {
  sel.innerHTML = '';
  for (const o of items) sel.append(new Option(o.label, o.id));
  if (keep && items.some((o) => o.id === keep)) sel.value = keep;
}

export async function refreshSources() {
  const list = await api.listSources();
  fill($('themSource'), list.them, $('themSource').value);
  fill($('micSource'), list.mic, $('micSource').value);
  $('themHint').textContent = PLATFORM_HINTS[list.platform] || '';
}

export function selectedSources() {
  return {
    them: $('themSource').value,
    mic: $('useMic').checked ? $('micSource').value : null,
  };
}

export function initSources(onError) {
  $('btnRefresh').addEventListener('click', () => refreshSources().catch(onError));
  $('useMic').addEventListener('change', (e) => { $('micField').hidden = !e.target.checked; });
  refreshSources().catch(onError);
}
