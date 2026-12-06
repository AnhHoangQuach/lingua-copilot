<p align="center"><img src="docs/logo.png" alt="Lingua Copilot" width="420" /></p>

# Lingua Copilot

Ứng dụng desktop nhẹ (Windows, macOS, Linux) chạy cạnh cuộc gọi video (Zoom, Google Meet, Teams, Discord...). App nghe người bên kia nói, hiện ngay bản dịch sang ngôn ngữ của bạn và gợi ý vài câu trả lời tự nhiên bằng ngôn ngữ người kia đang dùng, kèm nghĩa và cách đọc.

## Công nghệ

| Lớp | Công nghệ |
|---|---|
| Khung app | Tauri 2: lõi Rust, giao diện HTML/CSS/JS chạy trên trình duyệt có sẵn của hệ điều hành |
| Thu âm thanh | `capture-system-or-process-audio`: WASAPI (Windows), Core Audio (macOS 14.2+), PipeWire/PulseAudio (Linux); thu toàn hệ thống hoặc chỉ một ứng dụng |
| Nhận dạng giọng nói và dịch trực tiếp | Soniox `stt-rt-v6`, tự nhận ngôn ngữ, dịch một chiều sang ngôn ngữ của bạn |
| Gợi ý trả lời | Chọn trong Cài đặt: Claude API (mặc định `claude-opus-5-5`), model local qua API tương thích OpenAI (Ollama, LM Studio, llama.cpp…), Claude Code CLI hoặc Codex CLI. Mọi lựa chọn dùng chung prompt và JSON schema |
| Lưu key | Kho khoá của hệ điều hành (Keychain, Credential Manager, Secret Service) |

## Cách hoạt động

1. App thu âm thanh của người kia ở dạng PCM 16 kHz mono, lấy từ loa/tai nghe hoặc riêng từ ứng dụng gọi video.
2. Luồng âm thanh được gửi tới Soniox qua WebSocket. Soniox trả về chữ theo thời gian thực kèm bản dịch, rồi báo khi người kia ngừng nói.
3. Khi một câu kết thúc, đoạn hội thoại gần nhất được gửi tới AI đã chọn để tạo 1–5 gợi ý trả lời khác nhau.
4. (Tuỳ chọn) bật nghe thêm micro của bạn để gợi ý bám theo những gì bạn đã nói.

## Tải về

Vào trang [Releases](https://github.com/AnhHoangQuach/lingua-copilot/releases/latest) và tải file hợp với máy:

| Máy | File |
|---|---|
| macOS Apple Silicon (M1–M4) | `Lingua.Copilot_*_aarch64.dmg` |
| Windows 10/11 | `Lingua.Copilot_*_x64-setup.exe` |
| Ubuntu/Debian | `Lingua.Copilot_*_amd64.deb` |
| Linux khác | `Lingua.Copilot_*_amd64.AppImage` |

## Cần chuẩn bị

- **Soniox API key**: tạo trong Soniox Console (mục API Keys của project).
- **Một AI để gợi ý câu trả lời**, chọn trong ⚙ Cài đặt:

| Lựa chọn | Cần gì | Ghi chú |
|---|---|---|
| Claude API | Anthropic API key (https://console.anthropic.com, mục API Keys) | Nhanh và tốt nhất, trả tiền theo lượng dùng |
| Model local | Cài [Ollama](https://ollama.com) hoặc [LM Studio](https://lmstudio.ai), tải một model (VD `ollama pull qwen3:8b`) | Miễn phí, chạy hoàn toàn trên máy, nội dung không rời máy. Bấm ↻ để lấy danh sách model. Cũng dùng được với API tương thích OpenAI khác |
| Claude Code | Cài Claude Code và chạy `claude` để đăng nhập một lần | Dùng gói Claude sẵn có, không cần key. Trả lời dần từng thẻ, tiến trình được khởi động sẵn, mặc định model `haiku` |
| Codex | Cài Codex CLI và chạy `codex` để đăng nhập một lần | Dùng gói ChatGPT sẵn có, không cần key; mỗi lần chậm hơn vài giây |

Nút **Thử AI này** trong Cài đặt chạy thử một câu mẫu và báo mất bao nhiêu giây.

## Chạy từ mã nguồn

Cần Node.js 22+, Rust (stable) và các thư viện hệ thống Tauri yêu cầu (https://tauri.app/start/prerequisites/).

```bash
npm install
npm run dev          # chạy thử
npm run build        # đóng gói cho hệ điều hành đang dùng
npm test             # kiểm thử Rust
```

## Phát hành bản mới

Workflow `.github/workflows/build.yml` build bản cài cho macOS (Apple Silicon), Windows và Linux rồi đăng lên Releases. Có hai cách chạy:

- Vào tab **Actions › Build and release › Run workflow**, để nguyên ô “release” được chọn. Tag `v<phiên bản>` được tạo tự động.
- Hoặc đẩy một tag: `git tag v0.0.2 && git push origin v0.0.2`.

Nhớ tăng `version` trong `package.json`, `src-tauri/Cargo.toml` và `src-tauri/tauri.conf.json` trước khi gắn tag.

## Tính năng

- Nghe người bên kia, chép lời và dịch trực tiếp sang ngôn ngữ của bạn (Soniox).
- Họp nhiều người: tách từng giọng, đặt tên cho từng người, AI chỉ gợi ý khi câu đó hỏi bạn (gọi tên bạn, hỏi bạn hoặc hỏi cả nhóm).
- Gợi ý trả lời hiện dần, thẻ đầu tiên hiện ngay khi AI viết xong (Claude API). Hiện thời gian mỗi lần gợi ý và trung vị trong phiên.
- Hỏi nhanh: gõ "tôi muốn nói là…" bằng tiếng của bạn, nhận câu nói bằng tiếng người kia.
- Hồ sơ cuộc gọi: lưu sẵn bối cảnh, giọng điệu, ngôn ngữ và từ khoá cho từng kiểu cuộc gọi.
- Từ khoá chuyên ngành giúp nhận dạng đúng tên người, sản phẩm, thuật ngữ.
- Tự nối lại khi rớt mạng.
- Lịch sử cuộc gọi (tự bật trong Cài đặt): xem lại, tóm tắt kèm việc cần làm bằng AI, xuất Markdown vào thư mục Tải về.

## Giao diện

- Màn hình chính chia đôi: bên trái là hội thoại (lời gốc và bản dịch), bên phải là gợi ý trả lời có nút Chép. Cửa sổ hẹp thì hai phần xếp dọc.
- Nút **Thu gọn** biến app thành cửa sổ nổi nhỏ (cỡ S, M, L) chỉ hiện câu mới nhất của người kia và từng gợi ý một. Bấm nút mở rộng hoặc Esc để quay lại.
- Nút mặt trời/mặt trăng đổi giao diện tối/sáng, app nhớ lựa chọn này.

## Phím tắt

| Phím | Tác dụng |
|---|---|
| Ctrl/Cmd + Shift + Space | Ẩn/hiện cửa sổ |
| Ctrl/Cmd + Shift + Enter | Gợi ý ngay |
| Alt + 1..5 | Sao chép gợi ý số 1..5 |

## Lưu ý theo hệ điều hành

- **macOS 14.2 trở lên**: lần đầu bấm “Bắt đầu nghe”, macOS hỏi quyền thu âm thanh hệ thống. Bản build chưa ký nên lần đầu mở cần chuột phải › Open.
- **Windows 10/11**: SmartScreen có thể cảnh báo vì app chưa ký, chọn “More info › Run anyway”. Thu riêng một ứng dụng cần Windows bản 20348 trở lên.
- **Linux**: cần PipeWire 0.3.65+ hoặc PulseAudio 15+.
- Nên dùng **tai nghe** để micro không thu lại tiếng người kia.

## Quyền riêng tư

Âm thanh cuộc gọi được gửi tới Soniox, nội dung hội thoại được gửi tới AI bạn chọn để tạo gợi ý (với model local thì nội dung không rời khỏi máy). Hãy báo cho người cùng gọi nếu luật nơi bạn ở yêu cầu đồng ý khi thu âm cuộc gọi.

## Cấu trúc mã

Dự án có hai phần, theo cách tổ chức chuẩn của Tauri: `ui/` là giao diện chạy trong webview, `src-tauri/` là lõi Rust (thư mục này có tên cố định vì công cụ Tauri tìm cấu hình ở đó).

```
ui/                          Giao diện (HTML/CSS/JS thuần, không cần bundler)
  index.html                 Ba màn hình: làm việc, cửa sổ nổi gọn, cài đặt
  styles/app.css, fonts.css  Bộ màu vàng (tối và sáng), font đóng gói sẵn trong assets/fonts
  js/main.js                 Điểm khởi động, nối sự kiện từ lõi vào các view
  js/api.js                  Cầu nối duy nhất tới lõi Rust (invoke và sự kiện)
  js/dom.js, languages.js, theme.js   Tiện ích chung, đổi giao diện tối/sáng
  js/views/                  session, sources, strip, status, transcript, suggestions, compact, settings

src-tauri/                   Lõi Rust
  tauri.conf.json, Cargo.toml, capabilities/, icons/, Info.plist
  src/main.rs                Chỉ gọi lib::run()
  src/lib.rs                 Composition root: nơi duy nhất ghép các lớp cụ thể lại với nhau
  src/domain/                Nghiệp vụ thuần, không I/O: hội thoại, cài đặt, gợi ý, nguồn âm thanh, kết quả nhận dạng
  src/app/ports.rs           Các trait (port) mà ca sử dụng cần: SettingsRepository, AudioInput, SpeechToText, ReplySuggester, ModelCatalog, Presenter
  src/app/copilot.rs         Ca sử dụng: nghe cuộc gọi, ghép lượt nói, xin gợi ý (có test với adapter giả)
  src/infra/                 Adapter hạ tầng: audio (OS), soniox (STT), settings_store (file và keychain)
  src/infra/llm/             Gợi ý trả lời: prompt dùng chung, anthropic, openai_compat (model local), claude_code (stream, khởi động sẵn), cli (Codex)
  src/interface/             Adapter Tauri: commands, phím tắt, cửa sổ, TauriPresenter phát sự kiện lên giao diện
```

Phụ thuộc chỉ đi vào trong: `domain` không phụ thuộc lớp nào; `app` chỉ dùng `domain` và các port do chính nó định nghĩa, không biết đến Tauri, Soniox hay Claude; `infra` và `interface` cài đặt các port đó. Nhờ vậy có thể thay Soniox hoặc Claude bằng nhà cung cấp khác chỉ bằng một adapter mới, và test ca sử dụng không cần mạng hay thiết bị âm thanh.
