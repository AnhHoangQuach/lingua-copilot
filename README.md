<p align="center"><img src="docs/logo.png" alt="Lingua Copilot" width="420" /></p>

# Lingua Copilot

Ứng dụng desktop nhẹ (Windows, macOS, Linux) chạy cạnh cuộc gọi video (Zoom, Google Meet, Teams, Discord...). App nghe người bên kia nói, hiện ngay bản dịch sang ngôn ngữ của bạn và gợi ý vài câu trả lời tự nhiên bằng ngôn ngữ người kia đang dùng, kèm nghĩa và cách đọc.

## Tính năng

**Nghe và dịch**
- Nghe tiếng người bên kia: toàn bộ âm thanh hệ thống, hoặc chỉ riêng ứng dụng gọi video (Zoom, Meet, Teams…). Có thể bật thêm micro của bạn để AI biết bạn đã trả lời gì.
- Chép lời và dịch trực tiếp sang ngôn ngữ của bạn trong khi người kia đang nói, tự nhận ngôn ngữ.
- Từ khoá chuyên ngành (tên người, sản phẩm, thuật ngữ) để nhận dạng đúng hơn.
- Rớt mạng thì tự nối lại (tối đa 5 lần), giao diện báo đang nối lại.

**Họp nhiều người**
- Tách từng giọng nói, mỗi người một màu. Bấm vào nhãn "Người 2" để đặt tên (VD "Tanaka").
- AI đánh dấu câu nào đang hỏi bạn (nhãn "Hỏi bạn" kèm lý do) và mặc định chỉ gợi ý khi đúng là hỏi bạn. Bấm "Gợi ý ngay" hoặc phím tắt để luôn có gợi ý.

**Gợi ý trả lời**
- 1–5 câu trả lời ngắn bằng ngôn ngữ người kia (hoặc ngôn ngữ bạn chọn), kèm nghĩa tiếng Việt và cách đọc. Bấm để chép, hoặc Alt + 1..5.
- Gợi ý hiện dần từng thẻ (Claude API và Claude Code). Hiện số giây mỗi lần và trung vị trong phiên.
- Hỏi nhanh: gõ "tôi muốn nói là…" bằng tiếng của bạn, nhận câu nói bằng tiếng người kia.
- Chọn AI: Claude API, model chạy trên máy (Ollama, LM Studio…), Claude Code hoặc Codex.

**Cá nhân hoá**
- Tên của bạn, bối cảnh cuộc gọi, giọng điệu, ngôn ngữ trả lời.
- Hồ sơ cuộc gọi: lưu sẵn bộ thiết lập cho từng kiểu cuộc gọi (phỏng vấn, họp khách hàng…) và đổi nhanh trên thanh điều khiển.

**Kín đáo khi họp**
- Ẩn cửa sổ app khỏi chia sẻ màn hình và quay màn hình (bật sẵn, xem phần "Ẩn khỏi chia sẻ màn hình" bên dưới).
- Luôn nằm trên các cửa sổ khác, chế độ thu gọn thành cửa sổ nổi nhỏ (S, M, L), phím tắt ẩn/hiện.

**Sau cuộc gọi** (tắt sẵn, bật trong Cài đặt)
- Lưu lịch sử cuộc gọi trên máy, xem lại, AI tóm tắt kèm việc cần làm, xuất Markdown vào thư mục Tải về.

## Công nghệ

| Lớp | Công nghệ |
|---|---|
| Khung app | Tauri 2: lõi Rust, giao diện chạy trên webview có sẵn của hệ điều hành (WebView2, WKWebView, WebKitGTK), nên bản cài chỉ vài MB |
| Giao diện | HTML, CSS, JavaScript thuần (ES modules), không framework, không bundler. Font đóng gói sẵn (Alata, Be Vietnam Pro, Spline Sans Mono), không tải gì từ mạng |
| Thu âm thanh | Crate `capture-system-or-process-audio`: WASAPI (Windows), Core Audio process tap (macOS 14.2+), PipeWire/PulseAudio (Linux); PCM 16 kHz mono |
| Nhận dạng giọng nói, dịch, tách giọng | Soniox `stt-rt-v6` qua WebSocket: chép lời, dịch một chiều, tách người nói (diarization), phát hiện hết câu (endpoint), từ khoá ngữ cảnh |
| AI gợi ý | Claude API (HTTP, stream SSE, JSON schema), API tương thích OpenAI (Ollama, LM Studio, llama.cpp…), Claude Code CLI (`claude -p`, stream-json), Codex CLI (`codex exec`) |
| Bất đồng bộ | Tokio, reqwest, tokio-tungstenite |
| Lưu key | Crate `keyring`: Keychain (macOS), Credential Manager (Windows), Secret Service (Linux) |
| Đóng gói, phát hành | GitHub Actions + `tauri-action`: `.dmg` (Apple Silicon, ký ad-hoc), `.exe` (NSIS), `.deb`, `.AppImage` |

## Thiết kế và cách triển khai

### Luồng xử lý một câu nói

```
Âm thanh cuộc gọi ──► Soniox (WebSocket) ──► chữ + bản dịch + số người nói ──► Hội thoại
                                                     │ hết câu (endpoint)
                                                     ▼
                     Giao diện ◄── thẻ gợi ý (stream) ◄── AI đã chọn ◄── 40 lượt gần nhất + cài đặt
```

1. **Thu âm**: lõi Rust lấy âm thanh từ hệ điều hành ở dạng PCM 16 kHz mono và gửi liên tục lên Soniox. Có thể chỉ thu một ứng dụng để không lẫn nhạc hay thông báo.
2. **Chép lời và dịch**: Soniox trả từng mảnh chữ ngay khi nghe, kèm bản dịch và số thứ tự người nói. Chữ chưa chốt hiện mờ, chữ đã chốt hiện đậm.
3. **Ghép lượt nói**: lượt của một người kết thúc khi Soniox báo hết câu (im khoảng 1 giây) hoặc khi một giọng khác bắt đầu nói. Hội thoại giữ 40 lượt gần nhất để gửi cho AI, và giữ cả cuộc gọi nếu bật lịch sử.
4. **Xin gợi ý**: khi người kia nói xong một lượt, app gửi đoạn hội thoại gần nhất cùng tên bạn, bối cảnh, giọng điệu, ngôn ngữ tới AI. AI trả về một JSON theo schema cố định: ngôn ngữ nghe được, bản dịch, câu này có hỏi bạn không (kèm lý do), và các thẻ gợi ý.
5. **Hiện dần**: với Claude API và Claude Code, app đọc câu trả lời đang stream và hiện mỗi thẻ ngay khi thẻ đó viết xong, không chờ cả JSON.
6. **Bỏ yêu cầu cũ**: nếu người kia nói tiếp trong lúc AI đang trả lời, yêu cầu cũ bị huỷ (cả tiến trình CLI) và thẻ cũ được làm mờ, nên gợi ý luôn bám câu mới nhất.

### Phát hiện "câu này hỏi tôi"

Âm thanh không cho biết ai đang được hỏi, nên app kết hợp hai bước:
- **Soniox tách giọng**: mỗi lượt có nhãn người nói, bạn có thể đặt tên cho từng người.
- **AI phán đoán**: prompt yêu cầu AI đặt `addressed_to_me = true` khi câu gọi tên bạn (chấp nhận tên bị nghe nhầm), hỏi "bạn" ngay sau khi bạn vừa nói, hỏi cả nhóm, hoặc đang hỏi đáp qua lại với bạn. Gọi một-một thì gần như luôn là hỏi bạn. Nếu không phải hỏi bạn, app chỉ hiện bản dịch và lý do, không hiện gợi ý.

### Ẩn khỏi chia sẻ màn hình

Khi bật "Ẩn khỏi chia sẻ màn hình" (bật sẵn), app gọi `set_content_protected` của Tauri. Người khác trong cuộc gọi thấy màn hình bạn như bình thường, chỉ riêng cửa sổ Lingua Copilot không xuất hiện:
- **Windows 10 (2004) trở lên**: dùng `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)`. Zoom, Meet, Teams, OBS và phím PrintScreen đều không chụp được cửa sổ.
- **macOS**: dùng `NSWindow.sharingType = .none`. Lưu ý: từ macOS 15.4, các app quay màn hình bằng ScreenCaptureKit có thể vẫn thấy cửa sổ ([Apple Developer Forums](https://developer.apple.com/forums/thread/792152)). Trên Mac nên chia sẻ riêng một cửa sổ hoặc một tab thay vì cả màn hình.
- **Linux**: chưa có cơ chế này, cửa sổ vẫn hiện khi chia sẻ.

App cũng luôn nằm trên cùng, có chế độ thu gọn nhỏ và phím tắt Ctrl/Cmd + Shift + Space để ẩn ngay.

### Tốc độ

- Soniox chốt câu sau khoảng 1 giây im lặng (`max_endpoint_delay_ms: 1000`).
- Claude API dùng effort thấp và stream, nên chỉ phải chờ thẻ đầu tiên thay vì cả câu trả lời. Model nhỏ (Haiku) nhanh nhất.
- Claude Code: mỗi câu hỏi chạy một tiến trình `claude -p` không công cụ, không MCP, không lưu phiên. Tiến trình cho câu sau được khởi động sẵn trong lúc câu này đang trả lời, nên bỏ được thời gian khởi động. Mặc định model `haiku`.
- Thời gian mỗi lần gợi ý và trung vị trong phiên hiện ngay trên giao diện để bạn so sánh các AI.

### Dữ liệu được lưu ở đâu

- API key: kho khoá của hệ điều hành; nếu không có thì lưu trong file cài đặt.
- Cài đặt và hồ sơ cuộc gọi: file JSON trong thư mục cấu hình của app.
- Lịch sử cuộc gọi (chỉ khi bật): mỗi cuộc gọi một file JSON trong thư mục dữ liệu của app, xoá được trong màn hình Lịch sử.
- Không có máy chủ riêng: âm thanh chỉ đi tới Soniox, hội thoại chỉ đi tới AI bạn chọn.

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
  index.html                 Các màn hình: làm việc, cửa sổ nổi gọn, cài đặt, lịch sử
  styles/app.css, fonts.css  Bộ màu vàng (tối và sáng), font đóng gói sẵn trong assets/fonts
  js/main.js                 Điểm khởi động, nối sự kiện từ lõi vào các view
  js/api.js                  Cầu nối duy nhất tới lõi Rust (invoke và sự kiện)
  js/dom.js, languages.js, theme.js   Tiện ích chung, đổi giao diện tối/sáng
  js/views/                  session, sources, strip, status, transcript, suggestions, compact, settings, history

src-tauri/                   Lõi Rust
  tauri.conf.json, Cargo.toml, capabilities/, icons/, Info.plist
  src/main.rs                Chỉ gọi lib::run()
  src/lib.rs                 Composition root: nơi duy nhất ghép các lớp cụ thể lại với nhau
  src/domain/                Nghiệp vụ thuần, không I/O: hội thoại và người nói, cài đặt và hồ sơ, gợi ý, lịch sử, nguồn âm thanh, kết quả nhận dạng
  src/app/ports.rs           Các trait (port) mà ca sử dụng cần: SettingsRepository, AudioInput, SpeechToText, ReplySuggester, Summarizer, HistoryStore, ModelCatalog, Presenter
  src/app/copilot.rs         Ca sử dụng: nghe cuộc gọi, ghép lượt nói, xin gợi ý, hỏi nhanh, hồ sơ, lịch sử và tóm tắt (có test với adapter giả)
  src/infra/                 Adapter hạ tầng: audio (OS), soniox (STT, tự nối lại), settings_store (file và keychain), history_store (file JSON)
  src/infra/llm/             Gợi ý trả lời: prompt dùng chung, anthropic, openai_compat (model local), claude_code (stream, khởi động sẵn), cli (Codex)
  src/interface/             Adapter Tauri: commands, phím tắt, cửa sổ, TauriPresenter phát sự kiện lên giao diện
```

Phụ thuộc chỉ đi vào trong: `domain` không phụ thuộc lớp nào; `app` chỉ dùng `domain` và các port do chính nó định nghĩa, không biết đến Tauri, Soniox hay Claude; `infra` và `interface` cài đặt các port đó. Nhờ vậy có thể thay Soniox hoặc Claude bằng nhà cung cấp khác chỉ bằng một adapter mới, và test ca sử dụng không cần mạng hay thiết bị âm thanh.
