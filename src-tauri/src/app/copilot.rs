//! The copilot's use cases: listen to the call, keep the transcript, and ask
//! for reply suggestions when the other person finishes a turn.

use super::ports::{
    AudioInput, HistoryStore, ModelCatalog, PartialSink, PcmSink, Presenter, ReplySuggester,
    RunningCapture, SettingsRepository, SpeechToText, StreamOptions, Summarizer,
};
use crate::domain::audio::SourceList;
use crate::domain::conversation::{Conversation, Speaker, Turn};
use crate::domain::history::{CallListItem, CallRecord};
use crate::domain::settings::Settings;
use crate::domain::suggestion::{SuggestRequest, SuggestResult};
use crate::domain::transcript::SpeechEvent;
use std::sync::{Arc, Mutex, Weak};
use tokio::runtime::Handle;
use tokio::task::JoinHandle;

/// How many recent turns the suggester sees.
const CONTEXT_TURNS: usize = 24;

pub struct Deps {
    pub settings: Arc<dyn SettingsRepository>,
    pub audio: Arc<dyn AudioInput>,
    pub stt: Arc<dyn SpeechToText>,
    pub suggester: Arc<dyn ReplySuggester>,
    pub models: Arc<dyn ModelCatalog>,
    pub summarizer: Arc<dyn Summarizer>,
    pub history: Arc<dyn HistoryStore>,
    pub presenter: Arc<dyn Presenter>,
    pub runtime: Handle,
}

/// One capture and one speech stream per speaker.
struct Session {
    captures: Vec<Box<dyn RunningCapture>>,
    _sinks: Vec<PcmSink>,
    started_at: u64,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

impl Drop for Session {
    fn drop(&mut self) {
        self.captures.iter().for_each(|c| c.stop());
    }
}

pub struct Copilot {
    deps: Deps,
    conversation: Mutex<Conversation>,
    session: Mutex<Option<Session>>,
    suggest_task: Mutex<Option<JoinHandle<()>>>,
}

impl Copilot {
    pub fn new(deps: Deps) -> Arc<Self> {
        Arc::new(Self {
            deps,
            conversation: Mutex::new(Conversation::default()),
            session: Mutex::new(None),
            suggest_task: Mutex::new(None),
        })
    }

    // ---------- settings ----------

    pub fn settings(&self) -> Settings {
        self.deps.settings.load()
    }

    pub fn save_settings(&self, mut settings: Settings) -> Result<Settings, String> {
        settings.sync_active_profile();
        self.deps.settings.save(&settings)?;
        self.deps.presenter.apply_window_prefs(&settings);
        Ok(self.deps.settings.load())
    }

    /// Switch the call setup to a saved profile.
    pub fn use_profile(&self, name: &str) -> Result<Settings, String> {
        let mut s = self.settings();
        if !s.use_profile(name) {
            return Err(format!("Không có hồ sơ \"{name}\"."));
        }
        self.deps.settings.save(&s)?;
        Ok(s)
    }

    /// Save the current call setup as a named profile.
    pub fn save_profile(&self, name: &str) -> Result<Settings, String> {
        let mut s = self.settings();
        s.save_profile(name)?;
        self.deps.settings.save(&s)?;
        Ok(s)
    }

    pub fn delete_profile(&self, name: &str) -> Result<Settings, String> {
        let mut s = self.settings();
        s.delete_profile(name);
        self.deps.settings.save(&s)?;
        Ok(s)
    }

    pub fn apply_window_prefs(&self) {
        self.deps.presenter.apply_window_prefs(&self.settings());
    }

    // ---------- listening ----------

    pub fn list_sources(&self) -> SourceList {
        self.deps.audio.list_sources()
    }

    pub async fn start_listening(
        self: &Arc<Self>,
        them_source: String,
        mic_source: Option<String>,
    ) -> Result<(), String> {
        self.stop_listening();
        let settings = self.settings();
        if settings.soniox_key.is_empty() {
            return Err("Chưa có Soniox API key. Mở Cài đặt để nhập.".into());
        }
        self.clear_conversation();

        let mut channels = vec![(Speaker::Them, them_source)];
        if let Some(mic) = mic_source {
            channels.push((Speaker::Me, mic));
        }

        let mut session = Session {
            captures: Vec::new(),
            _sinks: Vec::new(),
            started_at: now_ms(),
        };
        for (speaker, source_id) in channels {
            // Live translation only for the other person, into my language.
            let opts = match speaker {
                Speaker::Them => StreamOptions {
                    api_key: settings.soniox_key.clone(),
                    language_hints: settings.their_languages.clone(),
                    translate_to: Some(settings.my_language.clone()),
                    diarize: true,
                    terms: settings.vocabulary.clone(),
                    context_text: settings.persona.clone(),
                },
                Speaker::Me => StreamOptions {
                    api_key: settings.soniox_key.clone(),
                    language_hints: vec![settings.my_language.clone()],
                    translate_to: None,
                    diarize: false,
                    terms: settings.vocabulary.clone(),
                    context_text: settings.persona.clone(),
                },
            };
            let me = Arc::downgrade(self);
            let sink = self.deps.stt.open(
                opts,
                Box::new(move |ev| {
                    if let Some(me) = Weak::upgrade(&me) {
                        me.on_speech(speaker, ev);
                    }
                }),
            );

            // Permission prompts and device setup block, so keep them off the async workers.
            let audio = self.deps.audio.clone();
            let presenter = self.deps.presenter.clone();
            let pcm = sink.clone();
            let capture = self
                .deps
                .runtime
                .spawn_blocking(move || {
                    audio.start(
                        &source_id,
                        pcm,
                        Box::new(move |msg| presenter.session_error(&msg)),
                    )
                })
                .await
                .map_err(|e| e.to_string())??;
            session.captures.push(capture);
            session._sinks.push(sink);
        }
        *self.session.lock().unwrap() = Some(session);
        self.deps.presenter.session_state(true);
        Ok(())
    }

    pub fn stop_listening(&self) {
        // Dropping the session stops the captures and closes the speech streams.
        let ended = self.session.lock().unwrap().take();
        self.deps.presenter.session_state(false);
        if let Some(session) = ended {
            let started_at = session.started_at;
            drop(session);
            self.save_call(started_at);
        }
    }

    /// Keep the finished call, if the user turned history on.
    fn save_call(&self, started_at: u64) {
        let settings = self.settings();
        if !settings.save_history {
            return;
        }
        let turns = self.conversation.lock().unwrap().finish();
        if turns.is_empty() {
            return;
        }
        let record = CallRecord::new(started_at, now_ms(), &settings.active_profile, &turns);
        if let Err(e) = self.deps.history.save(&record) {
            self.deps.presenter.session_error(&e);
        }
        self.publish_transcript();
    }

    // ---------- history ----------

    pub fn list_calls(&self) -> Vec<CallListItem> {
        self.deps.history.list()
    }

    pub fn load_call(&self, id: &str) -> Result<CallRecord, String> {
        self.deps.history.load(id)
    }

    pub fn delete_call(&self, id: &str) -> Result<(), String> {
        self.deps.history.delete(id)
    }

    /// Ask the AI for a summary and action items, and keep them with the call.
    pub async fn summarize_call(&self, id: &str) -> Result<CallRecord, String> {
        let mut record = self.deps.history.load(id)?;
        let turns: Vec<Turn> = record
            .turns
            .iter()
            .enumerate()
            .map(|(i, t)| t.to_turn(i as u64 + 1))
            .collect();
        let summary = self
            .deps
            .summarizer
            .summarize(&turns, &self.settings())
            .await?;
        record.summary = Some(summary);
        self.deps.history.save(&record)?;
        Ok(record)
    }

    pub fn clear_conversation(&self) {
        self.conversation.lock().unwrap().clear();
        self.publish_transcript();
    }

    /// Name one of the other voices ("2" -> "Tanaka") for this session.
    pub fn rename_speaker(&self, voice: &str, name: &str) {
        self.conversation.lock().unwrap().rename(voice, name);
        self.publish_transcript();
    }

    fn on_speech(self: &Arc<Self>, speaker: Speaker, ev: SpeechEvent) {
        let committed = match ev {
            SpeechEvent::Update(batch) => self.conversation.lock().unwrap().handle(speaker, &batch),
            SpeechEvent::Error(msg) => {
                let who = if speaker == Speaker::Them {
                    "Người kia"
                } else {
                    "Tôi"
                };
                self.deps.presenter.session_error(&format!("[{who}] {msg}"));
                return;
            }
            SpeechEvent::Reconnecting(n) => {
                self.deps.presenter.session_error(&format!(
                    "Mất kết nối nhận dạng giọng nói, đang nối lại (lần {n})..."
                ));
                return;
            }
            // An empty message tells the UI the problem is gone.
            SpeechEvent::Reconnected => return self.deps.presenter.session_error(""),
            SpeechEvent::Closed => return,
        };
        self.publish_transcript();
        if committed.iter().any(|t| t.speaker == Speaker::Them) && self.settings().auto_suggest {
            self.request_suggestions(false);
        }
    }

    fn publish_transcript(&self) {
        let snapshot = self.conversation.lock().unwrap().snapshot();
        self.deps.presenter.transcript(&snapshot);
    }

    // ---------- suggestions ----------

    /// Models available on an OpenAI-compatible server, for the Settings picker.
    pub async fn list_models(
        &self,
        base_url: String,
        api_key: String,
    ) -> Result<Vec<String>, String> {
        self.deps.models.list_models(base_url, api_key).await
    }

    /// Try settings that are not saved yet on a short sample conversation.
    pub async fn try_provider(&self, settings: Settings) -> Result<SuggestResult, String> {
        let sample = Conversation::sample_turn(
            "Hi, nice to meet you. Could you tell me a bit about yourself?",
            "en",
        );
        self.deps
            .suggester
            .suggest(
                &SuggestRequest::replies(vec![sample]),
                &settings,
                Arc::new(|_| {}),
            )
            .await
    }

    /// Ask for replies to the latest turns; a newer request cancels the one in flight.
    /// `asked` is true when the user asked (button or shortcut): then replies
    /// come even if the turn was not meant for them.
    pub fn request_suggestions(self: &Arc<Self>, asked: bool) {
        let turns: Vec<Turn> = self.conversation.lock().unwrap().recent(CONTEXT_TURNS);
        let Some(last_them) = turns.iter().rev().find(|t| t.speaker == Speaker::Them) else {
            return;
        };
        let turn_id = last_them.id;
        let mut settings = self.settings();
        if asked {
            settings.only_when_addressed = false;
        }
        self.run_suggester(SuggestRequest::replies(turns), settings, turn_id);
    }

    /// Quick ask: the user typed what they want to say in their own words;
    /// get ways to say it in the other person's language.
    pub fn quick_ask(self: &Arc<Self>, want: String) {
        if want.trim().is_empty() {
            return;
        }
        let turns = self.conversation.lock().unwrap().recent(CONTEXT_TURNS);
        let mut settings = self.settings();
        settings.only_when_addressed = false;
        let request = SuggestRequest {
            turns,
            want: Some(want),
        };
        self.run_suggester(request, settings, 0);
    }

    fn run_suggester(self: &Arc<Self>, request: SuggestRequest, settings: Settings, turn_id: u64) {
        self.deps.presenter.suggest_loading();
        let me = self.clone();
        let started = std::time::Instant::now();
        // First cards show while the rest are still being written.
        let presenter = self.deps.presenter.clone();
        let only_addressed = settings.only_when_addressed;
        let partial: PartialSink = Arc::new(move |mut r: SuggestResult| {
            if only_addressed && !r.addressed_to_me {
                return;
            }
            r.turn_id = turn_id;
            r.latency_ms = started.elapsed().as_millis() as u64;
            presenter.suggest_result(&r);
        });
        let task = self.deps.runtime.spawn(async move {
            match me
                .deps
                .suggester
                .suggest(&request, &settings, partial)
                .await
            {
                Ok(mut result) => {
                    result.turn_id = turn_id;
                    result.latency_ms = started.elapsed().as_millis() as u64;
                    if settings.only_when_addressed && !result.addressed_to_me {
                        result.suggestions.clear();
                    }
                    if request.want.is_none() {
                        me.conversation
                            .lock()
                            .unwrap()
                            .attach_translation(result.heard_translation.clone());
                        me.publish_transcript();
                    }
                    me.deps.presenter.suggest_result(&result);
                }
                Err(msg) => me.deps.presenter.suggest_error(&msg),
            }
        });
        if let Some(old) = self.suggest_task.lock().unwrap().replace(task) {
            old.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::ports::{BoxFuture, ErrorCallback, SpeechCallback};
    use crate::domain::audio::SourceOption;
    use crate::domain::conversation::Snapshot;
    use crate::domain::history::CallSummary;
    use crate::domain::suggestion::{SuggestResult, Suggestion};
    use crate::domain::transcript::TokenBatch;

    #[derive(Default)]
    struct FakeSettings(Mutex<Settings>);
    impl SettingsRepository for FakeSettings {
        fn load(&self) -> Settings {
            self.0.lock().unwrap().clone()
        }
        fn save(&self, s: &Settings) -> Result<(), String> {
            *self.0.lock().unwrap() = s.clone();
            Ok(())
        }
    }

    struct FakeAudio;
    struct FakeCapture;
    impl RunningCapture for FakeCapture {
        fn stop(&self) {}
    }
    impl AudioInput for FakeAudio {
        fn list_sources(&self) -> SourceList {
            let opt = SourceOption {
                id: "system".into(),
                label: "System".into(),
            };
            SourceList {
                them: vec![opt.clone()],
                mic: vec![opt],
                platform: "test",
            }
        }
        fn start(
            &self,
            _: &str,
            _: PcmSink,
            _: ErrorCallback,
        ) -> Result<Box<dyn RunningCapture>, String> {
            Ok(Box::new(FakeCapture))
        }
    }

    /// Keeps each stream's callback so the test can play the role of the STT service.
    #[derive(Default)]
    struct FakeStt(Mutex<Vec<SpeechCallback>>);
    impl SpeechToText for FakeStt {
        fn open(&self, _: StreamOptions, on_event: SpeechCallback) -> PcmSink {
            self.0.lock().unwrap().push(on_event);
            Arc::new(|_| {})
        }
    }

    /// Records calls; answers "not for you" when `not_addressed` is set.
    #[derive(Default)]
    struct FakeSuggester {
        calls: Mutex<Vec<usize>>,
        only_when_addressed: Mutex<Vec<bool>>,
        not_addressed: std::sync::atomic::AtomicBool,
    }
    impl ReplySuggester for FakeSuggester {
        fn suggest<'a>(
            &'a self,
            req: &'a SuggestRequest,
            settings: &'a Settings,
            _: PartialSink,
        ) -> BoxFuture<'a, Result<SuggestResult, String>> {
            self.calls.lock().unwrap().push(req.turns.len());
            self.only_when_addressed
                .lock()
                .unwrap()
                .push(settings.only_when_addressed);
            let addressed = !self.not_addressed.load(std::sync::atomic::Ordering::SeqCst);
            Box::pin(async move {
                Ok(SuggestResult {
                    heard_language: "en".into(),
                    heard_translation: "Xin chào".into(),
                    addressed_to_me: addressed,
                    addressed_reason: String::new(),
                    turn_id: 0,
                    latency_ms: 0,
                    partial: false,
                    suggestions: vec![Suggestion {
                        intent: "chào".into(),
                        reply: "Hi!".into(),
                        meaning: "Chào!".into(),
                        pronunciation: String::new(),
                    }],
                })
            })
        }
    }

    struct FakeSummarizer;
    impl Summarizer for FakeSummarizer {
        fn summarize<'a>(
            &'a self,
            turns: &'a [Turn],
            _: &'a Settings,
        ) -> BoxFuture<'a, Result<CallSummary, String>> {
            let n = turns.len();
            Box::pin(async move {
                Ok(CallSummary {
                    title: format!("{n} lượt"),
                    ..CallSummary::default()
                })
            })
        }
    }

    #[derive(Default)]
    struct MemoryHistory(Mutex<Vec<CallRecord>>);
    impl HistoryStore for MemoryHistory {
        fn save(&self, r: &CallRecord) -> Result<(), String> {
            let mut all = self.0.lock().unwrap();
            all.retain(|x| x.id != r.id);
            all.push(r.clone());
            Ok(())
        }
        fn list(&self) -> Vec<CallListItem> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .map(|r| r.list_item())
                .collect()
        }
        fn load(&self, id: &str) -> Result<CallRecord, String> {
            self.0
                .lock()
                .unwrap()
                .iter()
                .find(|r| r.id == id)
                .cloned()
                .ok_or("none".into())
        }
        fn delete(&self, id: &str) -> Result<(), String> {
            self.0.lock().unwrap().retain(|r| r.id != id);
            Ok(())
        }
    }

    struct FakeModels;
    impl ModelCatalog for FakeModels {
        fn list_models(&self, _: String, _: String) -> BoxFuture<'_, Result<Vec<String>, String>> {
            Box::pin(async { Ok(vec!["qwen3:8b".into()]) })
        }
    }

    #[derive(Default)]
    struct FakePresenter(Mutex<Vec<String>>);
    impl FakePresenter {
        fn log(&self, s: impl Into<String>) {
            self.0.lock().unwrap().push(s.into());
        }
        fn has(&self, s: &str) -> bool {
            self.0.lock().unwrap().iter().any(|e| e == s)
        }
    }
    impl Presenter for FakePresenter {
        fn transcript(&self, _: &Snapshot) {
            self.log("transcript");
        }
        fn suggest_loading(&self) {
            self.log("loading");
        }
        fn suggest_result(&self, r: &SuggestResult) {
            let first = r.suggestions.first().map_or("none", |x| x.reply.as_str());
            self.log(format!("result:{first}:turn{}", r.turn_id));
        }
        fn suggest_error(&self, m: &str) {
            self.log(format!("suggest-error:{m}"));
        }
        fn session_error(&self, m: &str) {
            self.log(format!("session-error:{m}"));
        }
        fn session_state(&self, on: bool) {
            self.log(format!("listening:{on}"));
        }
        fn apply_window_prefs(&self, _: &Settings) {
            self.log("window");
        }
    }

    struct Harness {
        copilot: Arc<Copilot>,
        history: Arc<MemoryHistory>,
        settings: Arc<FakeSettings>,
        stt: Arc<FakeStt>,
        suggester: Arc<FakeSuggester>,
        presenter: Arc<FakePresenter>,
    }

    fn harness(soniox_key: &str) -> Harness {
        let settings = Arc::new(FakeSettings::default());
        settings.0.lock().unwrap().soniox_key = soniox_key.into();
        let stt = Arc::new(FakeStt::default());
        let suggester = Arc::new(FakeSuggester::default());
        let presenter = Arc::new(FakePresenter::default());
        let history = Arc::new(MemoryHistory::default());
        let copilot = Copilot::new(Deps {
            settings: settings.clone(),
            audio: Arc::new(FakeAudio),
            stt: stt.clone(),
            suggester: suggester.clone(),
            models: Arc::new(FakeModels),
            summarizer: Arc::new(FakeSummarizer),
            history: history.clone(),
            presenter: presenter.clone(),
            runtime: Handle::current(),
        });
        Harness {
            copilot,
            history,
            settings,
            stt,
            suggester,
            presenter,
        }
    }

    fn said(text: &str) -> SpeechEvent {
        SpeechEvent::Update(TokenBatch {
            final_text: text.into(),
            language: Some("en".into()),
            endpoint: true,
            ..TokenBatch::default()
        })
    }

    async fn settle() {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    #[tokio::test]
    async fn refuses_to_listen_without_soniox_key() {
        let h = harness("");
        let err = h
            .copilot
            .start_listening("system".into(), None)
            .await
            .unwrap_err();
        assert!(err.contains("Soniox"));
        assert!(h.stt.0.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn their_finished_turn_triggers_suggestions() {
        let h = harness("key");
        h.copilot
            .start_listening("system".into(), Some("mic".into()))
            .await
            .unwrap();
        assert_eq!(h.stt.0.lock().unwrap().len(), 2, "one stream per speaker");
        assert!(h.presenter.has("listening:true"));

        (h.stt.0.lock().unwrap()[0])(said("Hello there"));
        settle().await;

        assert_eq!(*h.suggester.calls.lock().unwrap(), vec![1]);
        assert!(h.presenter.has("result:Hi!:turn1"));
    }

    #[tokio::test]
    async fn my_own_turn_does_not_trigger_suggestions() {
        let h = harness("key");
        h.copilot
            .start_listening("system".into(), Some("mic".into()))
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[1])(said("Xin chào"));
        settle().await;
        assert!(h.suggester.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn auto_suggest_off_waits_for_manual_request() {
        let h = harness("key");
        h.settings.0.lock().unwrap().auto_suggest = false;
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[0])(said("Hello"));
        settle().await;
        assert!(h.suggester.calls.lock().unwrap().is_empty());

        h.copilot.request_suggestions(true);
        settle().await;
        assert_eq!(h.suggester.calls.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn trying_a_provider_uses_a_sample_turn_and_keeps_the_transcript() {
        let h = harness("key");
        let r = h.copilot.try_provider(Settings::default()).await.unwrap();
        assert_eq!(r.suggestions[0].reply, "Hi!");
        assert_eq!(*h.suggester.calls.lock().unwrap(), vec![1]);
        assert!(!h.presenter.has("transcript"));
        assert_eq!(
            h.copilot
                .list_models(String::new(), String::new())
                .await
                .unwrap(),
            vec!["qwen3:8b"]
        );
    }

    #[tokio::test]
    async fn speech_errors_name_the_speaker() {
        let h = harness("key");
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[0])(SpeechEvent::Error("boom".into()));
        assert!(h.presenter.has("session-error:[Người kia] boom"));
    }

    #[tokio::test]
    async fn turns_for_someone_else_get_no_replies_unless_asked() {
        let h = harness("key");
        h.suggester
            .not_addressed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[0])(said("Mai, can you share your screen?"));
        settle().await;
        assert!(h.presenter.has("result:none:turn1"));

        // The user pressed "suggest": replies come anyway.
        h.copilot.request_suggestions(true);
        settle().await;
        assert!(h.presenter.has("result:Hi!:turn1"));
        assert_eq!(
            *h.suggester.only_when_addressed.lock().unwrap(),
            vec![true, false]
        );
    }

    #[tokio::test]
    async fn names_given_to_voices_reach_the_transcript() {
        let h = harness("key");
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[0])(SpeechEvent::Update(TokenBatch {
            final_text: "Hello".into(),
            voice: Some("2".into()),
            endpoint: true,
            ..TokenBatch::default()
        }));
        h.copilot.rename_speaker("2", "Tanaka");
        let turns = h.copilot.conversation.lock().unwrap().recent(5);
        assert_eq!(turns[0].name.as_deref(), Some("Tanaka"));
    }

    #[tokio::test]
    async fn quick_ask_works_without_anyone_speaking() {
        let h = harness("key");
        h.suggester
            .not_addressed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        h.copilot.quick_ask("  ".into());
        settle().await;
        assert!(h.suggester.calls.lock().unwrap().is_empty());
        h.copilot.quick_ask("xin dời họp".into());
        settle().await;
        // Always answered, even though the fake says "not addressed".
        assert!(h.presenter.has("result:Hi!:turn0"));
    }

    #[tokio::test]
    async fn finished_calls_are_kept_only_when_history_is_on() {
        let h = harness("key");
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[0])(said("Hello"));
        h.copilot.stop_listening();
        assert!(
            h.copilot.list_calls().is_empty(),
            "history is off by default"
        );

        h.settings.0.lock().unwrap().save_history = true;
        h.copilot
            .start_listening("system".into(), None)
            .await
            .unwrap();
        (h.stt.0.lock().unwrap()[1])(said("Hello"));
        (h.stt.0.lock().unwrap()[1])(SpeechEvent::Update(TokenBatch {
            final_text: "Unfinished".into(),
            ..TokenBatch::default()
        }));
        h.copilot.stop_listening();
        h.copilot.stop_listening(); // a second stop saves nothing more
        let calls = h.copilot.list_calls();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].turns, 2, "the unfinished turn is kept too");

        let r = h.copilot.summarize_call(&calls[0].id).await.unwrap();
        assert_eq!(r.summary.unwrap().title, "2 lượt");
        assert!(h.history.0.lock().unwrap()[0].summary.is_some());
    }
}
