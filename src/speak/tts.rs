//! Local Piper synthesis behind a narrow, in-memory boundary.
//!
//! Piper owns phonemization and ONNX inference. Independence starts one
//! long-lived Piper worker (`tools/piper_worker.py`, embedded in this binary)
//! when speech starts, waits until it has loaded the voice, then sends it one
//! sentence at a time over stdin and reads WAV bytes back from stdout. Audio
//! stays in memory: no shell, no network port, and no temporary files.
//!
//! Anything going wrong with the worker is fatal: it is part of the
//! application, so Independence stops with an error rather than speaking
//! some answers and silently dropping others.

use std::{
    env,
    ffi::{OsStr, OsString},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use serde::Deserialize;
use thiserror::Error;
use tracing::info;

use crate::telemetry;

/// The local Piper model used unless the user chooses another explicit path.
pub const DEFAULT_HAL_MODEL: &str = "local-data/piper/hal/hal.onnx";
pub const DEFAULT_PIPER_COMMAND: &str = "piper";

/// Configuration for an installed local Piper CLI and an explicit voice pair.
///
/// `piper-tts` expects the ONNX model and its JSON configuration side by side.
/// The path is configurable so no model has to live in this repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PiperConfig {
    command: OsString,
    model_path: PathBuf,
    config_path: PathBuf,
}

impl PiperConfig {
    pub fn from_environment() -> Self {
        Self::from_environment_with_defaults(
            OsString::from(DEFAULT_PIPER_COMMAND),
            PathBuf::from(DEFAULT_HAL_MODEL),
        )
    }

    /// Resolves the existing Piper environment overrides over caller-provided
    /// defaults.  A hardware profile can therefore choose portable local
    /// paths without mutating process-wide environment variables.
    pub fn from_environment_with_defaults(
        default_command: OsString,
        default_model: PathBuf,
    ) -> Self {
        let model_path = env::var_os("INDEPENDENCE_TTS_MODEL")
            .map(PathBuf::from)
            .unwrap_or(default_model);
        let config_path = env::var_os("INDEPENDENCE_TTS_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(format!("{}.json", model_path.display())));
        let command = env::var_os("INDEPENDENCE_PIPER_COMMAND").unwrap_or(default_command);

        Self::new(command, model_path, config_path)
    }

    pub fn new(command: impl Into<OsString>, model_path: PathBuf, config_path: PathBuf) -> Self {
        Self {
            command: command.into(),
            model_path,
            config_path,
        }
    }

    pub fn command(&self) -> &std::ffi::OsStr {
        &self.command
    }

    pub fn model_path(&self) -> &std::path::Path {
        &self.model_path
    }

    pub fn config_path(&self) -> &std::path::Path {
        &self.config_path
    }
}

/// Piper's Chinese "pinyin" voices need a separate pronunciation model
/// (g2pW). If it is missing, Piper downloads it from the internet on first
/// use. Independence never lets that happen silently: the model must already
/// be in this folder next to the voice, or the voice is refused.
pub const PRONUNCIATION_MODEL_DIR: &str = "g2pW";
const PRONUNCIATION_MODEL_FILE: &str = "g2pw.onnx";

/// Piper runs with the voice's folder as its working directory, so the
/// resources it looks for relative to that (g2pW) are found next to the voice
/// instead of wherever Independence was started.
fn voice_directory(config: &PiperConfig) -> PathBuf {
    std::path::absolute(&config.model_path)
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The pronunciation-model folder this voice needs, if it needs one. Only
/// the voice's own config decides (`"phoneme_type": "pinyin"`); an unreadable
/// config is reported by synthesis itself.
pub fn pronunciation_model_dir(config: &PiperConfig) -> Option<PathBuf> {
    let bytes = std::fs::read(&config.config_path).ok()?;
    let voice: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    (voice
        .get("phoneme_type")
        .and_then(serde_json::Value::as_str)
        == Some("pinyin"))
    .then(|| voice_directory(config).join(PRONUNCIATION_MODEL_DIR))
}

/// Refuses a voice that would make Piper download something while it speaks.
pub fn check_voice_is_offline(config: &PiperConfig) -> Result<(), SynthesisError> {
    match pronunciation_model_dir(config) {
        Some(directory) if !directory.join(PRONUNCIATION_MODEL_FILE).is_file() => {
            Err(SynthesisError::MissingPronunciationModel(directory))
        }
        _ => Ok(()),
    }
}

/// A generation-stamped request. The speech worker changes generation before
/// cancelling, so a late local process result cannot reach playback.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SynthesisRequest {
    pub utterance_id: u64,
    pub generation: u64,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum SynthesisResult {
    Audio(Vec<u8>),
    Cancelled,
}

/// Small test seam for real Piper and controllable fake synthesis. It exists
/// because automated tests must not require model weights or a local engine.
pub trait Synthesizer {
    fn synthesize(
        &mut self,
        request: &SynthesisRequest,
        current_generation: &AtomicU64,
    ) -> Result<SynthesisResult, SynthesisError>;
}

/// The worker program. It is compiled into Independence so there is no second
/// file to find, install, or keep in sync.
const WORKER_SCRIPT: &str = include_str!("../../tools/piper_worker.py");
/// How long startup waits for the worker to load the voice. The laptop loads
/// HAL in about 1 s; this leaves room for the Pi's slower CPU.
pub const WORKER_START_TIMEOUT: Duration = Duration::from_secs(10);
/// How long one sentence may take. A loaded voice needs well under a second
/// for a sentence on the laptop; longer means the worker is stuck.
pub const SENTENCE_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the worker gets to exit by itself after its input closes.
const WORKER_EXIT_GRACE: Duration = Duration::from_secs(2);
/// No sentence produces anywhere near this much audio (it is ~25 minutes at
/// 22 kHz); a larger header means the worker's output is corrupt.
const MAX_WAV_BYTES: usize = 64 * 1024 * 1024;

/// The Python that runs Piper: the `python3` or `python` installed next to the
/// Piper command (a virtual environment, as on the Pi), else `python3`.
pub fn piper_python(command: &OsStr) -> PathBuf {
    let command = Path::new(command);
    let resolved = if command.components().count() > 1 {
        Some(command.to_path_buf())
    } else {
        env::var_os("PATH").and_then(|paths| {
            env::split_paths(&paths)
                .map(|directory| directory.join(command))
                .find(|candidate| candidate.is_file())
        })
    };
    resolved
        .as_deref()
        .and_then(Path::parent)
        .and_then(|directory| {
            ["python3", "python"]
                .into_iter()
                .map(|name| directory.join(name))
                .find(|candidate| candidate.is_file())
        })
        .unwrap_or_else(|| PathBuf::from("python3"))
}

/// One line the worker writes to stdout. Audio replies are followed by
/// exactly `bytes` bytes of WAV.
#[derive(Deserialize)]
struct WorkerHeader {
    #[serde(default)]
    ready: bool,
    load_ms: Option<u64>,
    id: Option<u64>,
    bytes: Option<usize>,
    error: Option<String>,
}

enum WorkerMessage {
    Ready { load_ms: u64 },
    LoadFailed(String),
    Audio { id: u64, wav: Vec<u8> },
    Failed { error: String },
    Corrupt,
}

/// The long-lived Piper process. It is created by [`PiperWorker::start`],
/// which returns only once the voice is loaded, and it is stopped when this
/// value is dropped (speech shutdown, or Independence exiting).
pub struct PiperWorker {
    config: PiperConfig,
    child: Child,
    stdin: Option<ChildStdin>,
    messages: Receiver<WorkerMessage>,
    reader: Option<thread::JoinHandle<()>>,
    next_id: u64,
    sentence_timeout: Duration,
}

impl PiperWorker {
    /// Starts the worker and waits for the voice to load. Fails if the voice
    /// is missing, would need a download, or does not load within
    /// [`WORKER_START_TIMEOUT`].
    pub fn start(config: PiperConfig) -> Result<Self, SynthesisError> {
        let python = piper_python(&config.command);
        Self::start_with(
            config,
            python,
            WORKER_SCRIPT,
            WORKER_START_TIMEOUT,
            SENTENCE_TIMEOUT,
        )
    }

    /// Tests run a fake worker script instead of real Piper.
    fn start_with(
        config: PiperConfig,
        python: PathBuf,
        script: &str,
        timeout: Duration,
        sentence_timeout: Duration,
    ) -> Result<Self, SynthesisError> {
        if !config.model_path.is_file() {
            return Err(SynthesisError::MissingModel(config.model_path.clone()));
        }
        if !config.config_path.is_file() {
            return Err(SynthesisError::MissingConfig(config.config_path.clone()));
        }
        check_voice_is_offline(&config)?;

        let started = Instant::now();
        // Absolute paths, because the worker runs in the voice's folder.
        let model_path =
            std::path::absolute(&config.model_path).unwrap_or_else(|_| config.model_path.clone());
        let config_path =
            std::path::absolute(&config.config_path).unwrap_or_else(|_| config.config_path.clone());
        // `-P` keeps the voice folder (the working directory) off Python's
        // import path, so a stray .py file there is never imported.
        // stderr is discarded: Piper's diagnostics could include sentence text.
        let mut child = Command::new(&python)
            .current_dir(voice_directory(&config))
            .arg("-P")
            .arg("-c")
            .arg(script)
            .arg("--model")
            .arg(&model_path)
            .arg("--config")
            .arg(&config_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|source| SynthesisError::Spawn {
                command: python.display().to_string(),
                source,
            })?;
        let stdin = child.stdin.take().ok_or(SynthesisError::MissingStdin)?;
        let stdout = child.stdout.take().ok_or(SynthesisError::MissingStdout)?;
        let (sender, messages) = mpsc::channel();
        let reader = thread::Builder::new()
            .name("independence-piper-reader".to_owned())
            .spawn(move || read_messages(stdout, sender))
            .map_err(SynthesisError::ReadOutput)?;

        let mut worker = Self {
            config,
            child,
            stdin: Some(stdin),
            messages,
            reader: Some(reader),
            next_id: 0,
            sentence_timeout,
        };
        // On any error below, dropping `worker` stops the process.
        match worker.messages.recv_timeout(timeout) {
            Ok(WorkerMessage::Ready { load_ms }) => {
                let startup_ms = started.elapsed().as_millis() as u64;
                info!(
                    target: "speech",
                    event = "piper_worker_ready",
                    load_ms,
                    startup_ms,
                    "speech"
                );
                telemetry::run_event(
                    "piper.worker.start",
                    "ready",
                    telemetry::fields([
                        ("load_ms", serde_json::json!(load_ms)),
                        ("startup_ms", serde_json::json!(startup_ms)),
                    ]),
                );
                Ok(worker)
            }
            Ok(WorkerMessage::LoadFailed(reason)) => Err(SynthesisError::WorkerLoadFailed(reason)),
            Ok(_) => Err(SynthesisError::WorkerProtocol),
            Err(RecvTimeoutError::Timeout) => Err(SynthesisError::WorkerStartTimedOut(timeout)),
            Err(RecvTimeoutError::Disconnected) => {
                let code = worker.child.wait().ok().and_then(|status| status.code());
                Err(SynthesisError::WorkerExitedBeforeReady {
                    python: python.display().to_string(),
                    code,
                })
            }
        }
    }

    #[cfg(test)]
    fn process_id(&self) -> u32 {
        self.child.id()
    }
}

impl Synthesizer for PiperWorker {
    fn synthesize(
        &mut self,
        request: &SynthesisRequest,
        current_generation: &AtomicU64,
    ) -> Result<SynthesisResult, SynthesisError> {
        if generation_changed(request.generation, current_generation) {
            return Ok(SynthesisResult::Cancelled);
        }
        // Checked on every utterance: Piper loads g2pW lazily, so a
        // pronunciation model removed while running must still not become a
        // download.
        check_voice_is_offline(&self.config)?;

        self.next_id += 1;
        let id = self.next_id;
        let mut line = serde_json::to_vec(&serde_json::json!({ "id": id, "text": request.text }))
            .map_err(|_| SynthesisError::WorkerProtocol)?;
        line.push(b'\n');
        let stdin = self.stdin.as_mut().ok_or(SynthesisError::WorkerStopped)?;
        stdin
            .write_all(&line)
            .and_then(|()| stdin.flush())
            .map_err(|_| SynthesisError::WorkerStopped)?;

        // A sentence already being prepared when ESC is pressed is allowed to
        // finish (a fraction of a second) and is then discarded below; the
        // voice stays loaded. Playback itself stops immediately elsewhere.
        let wav = match self.messages.recv_timeout(self.sentence_timeout) {
            Ok(WorkerMessage::Audio { id: reply, wav }) if reply == id => wav,
            Ok(WorkerMessage::Failed { error }) => {
                return Err(SynthesisError::WorkerSynthesisFailed(error));
            }
            Ok(_) => return Err(SynthesisError::WorkerProtocol),
            Err(RecvTimeoutError::Timeout) => {
                return Err(SynthesisError::WorkerTimedOut(self.sentence_timeout));
            }
            Err(RecvTimeoutError::Disconnected) => return Err(SynthesisError::WorkerStopped),
        };

        if generation_changed(request.generation, current_generation) {
            return Ok(SynthesisResult::Cancelled);
        }
        if wav.is_empty() {
            return Err(SynthesisError::EmptyAudio);
        }
        Ok(SynthesisResult::Audio(wav))
    }
}

impl Drop for PiperWorker {
    /// Closing stdin tells the worker to exit; it is killed if it has not
    /// exited within [`WORKER_EXIT_GRACE`]. If Independence itself is killed,
    /// the operating system closes stdin and the worker exits the same way.
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + WORKER_EXIT_GRACE;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(10));
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    break;
                }
            }
        }
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
        info!(target: "speech", event = "piper_worker_stopped", "speech");
    }
}

/// Reads worker replies until its stdout closes; the channel closing is how
/// the waiting side learns the worker stopped.
fn read_messages(stdout: ChildStdout, sender: Sender<WorkerMessage>) {
    let mut stdout = BufReader::new(stdout);
    let mut line = Vec::new();
    loop {
        line.clear();
        match stdout.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        let message = match serde_json::from_slice::<WorkerHeader>(&line) {
            Ok(WorkerHeader {
                ready: true,
                load_ms,
                ..
            }) => WorkerMessage::Ready {
                load_ms: load_ms.unwrap_or_default(),
            },
            Ok(WorkerHeader {
                id: None,
                error: Some(reason),
                ..
            }) => WorkerMessage::LoadFailed(reason),
            Ok(WorkerHeader {
                error: Some(error), ..
            }) => WorkerMessage::Failed { error },
            Ok(WorkerHeader {
                id: Some(id),
                bytes: Some(bytes),
                ..
            }) if bytes <= MAX_WAV_BYTES => {
                let mut wav = vec![0; bytes];
                if stdout.read_exact(&mut wav).is_err() {
                    return;
                }
                WorkerMessage::Audio { id, wav }
            }
            _ => WorkerMessage::Corrupt,
        };
        let corrupt = matches!(message, WorkerMessage::Corrupt);
        if sender.send(message).is_err() || corrupt {
            return;
        }
    }
}

fn generation_changed(expected: u64, current: &AtomicU64) -> bool {
    current.load(Ordering::Acquire) != expected
}

#[derive(Debug, Error)]
pub enum SynthesisError {
    #[error("Piper model file is missing: {0}")]
    MissingModel(PathBuf),

    #[error("Piper model configuration file is missing: {0}")]
    MissingConfig(PathBuf),

    #[error(
        "this Piper voice needs the g2pW pronunciation model in {0}, and Piper would download it from the internet while speaking. Download it once first (see docs/voice-and-language.md)"
    )]
    MissingPronunciationModel(PathBuf),

    #[error("could not start Piper's Python ({command}): {source}")]
    Spawn {
        command: String,
        #[source]
        source: io::Error,
    },

    #[error("the Piper worker did not provide stdin")]
    MissingStdin,

    #[error("the Piper worker did not provide stdout")]
    MissingStdout,

    #[error("could not read the Piper worker's output: {0}")]
    ReadOutput(#[source] io::Error),

    #[error("Piper could not load the voice: {0}")]
    WorkerLoadFailed(String),

    #[error(
        "the Piper worker ({python}) exited before the voice loaded{code}. Check that this Python has piper-tts 1.8 installed and is Python 3.11 or newer",
        code = exit_code(*code)
    )]
    WorkerExitedBeforeReady { python: String, code: Option<i32> },

    #[error("Piper did not finish loading the voice within {0:?}")]
    WorkerStartTimedOut(Duration),

    #[error("the Piper worker stopped")]
    WorkerStopped,

    #[error("Piper took longer than {0:?} to speak one sentence")]
    WorkerTimedOut(Duration),

    #[error("Piper failed to speak a sentence ({0})")]
    WorkerSynthesisFailed(String),

    #[error("the Piper worker sent an unexpected reply")]
    WorkerProtocol,

    #[error("local Piper returned no audio")]
    EmptyAudio,
}

impl SynthesisError {
    /// A fixed label for logs and telemetry; never contains sentence text.
    pub fn failure_class(&self) -> &'static str {
        match self {
            Self::MissingModel(_) => "missing_model",
            Self::MissingConfig(_) => "missing_config",
            Self::MissingPronunciationModel(_) => "missing_pronunciation_model",
            Self::Spawn { .. } => "spawn_failed",
            Self::MissingStdin | Self::MissingStdout | Self::ReadOutput(_) => "worker_io",
            Self::WorkerLoadFailed(_) => "voice_load_failed",
            Self::WorkerExitedBeforeReady { .. } => "worker_exited_before_ready",
            Self::WorkerStartTimedOut(_) => "worker_start_timed_out",
            Self::WorkerStopped => "worker_stopped",
            Self::WorkerTimedOut(_) => "sentence_timed_out",
            Self::WorkerSynthesisFailed(_) => "synthesis_failed",
            Self::WorkerProtocol => "worker_protocol",
            Self::EmptyAudio => "empty_audio",
        }
    }
}

fn exit_code(code: Option<i32>) -> String {
    match code {
        Some(code) => format!(" with status {code}"),
        None => " after a signal".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsString,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    use std::time::{Duration, Instant};

    use super::{
        PiperConfig, PiperWorker, SynthesisError, SynthesisRequest, SynthesisResult, Synthesizer,
        check_voice_is_offline, generation_changed, piper_python, pronunciation_model_dir,
    };

    /// A fake worker speaking the real protocol. `{before}` runs before the
    /// ready line and `{per_request}` before each reply, so tests can make it
    /// slow, broken, or crash at a chosen moment.
    fn fake_worker(before: &str, per_request: &str) -> String {
        format!(
            r#"
import json, sys, time, signal
signal.signal(signal.SIGINT, signal.SIG_IGN)
out = sys.stdout.buffer
{before}
out.write(b'{{"ready": true, "load_ms": 1}}\n'); out.flush()
count = 0
for line in sys.stdin.buffer:
    count += 1
    request = json.loads(line)
{per_request}
    audio = b"RIFF-fake-" + str(len(request["text"])).encode()
    out.write(json.dumps({{"id": request["id"], "bytes": len(audio)}}).encode() + b"\n" + audio)
    out.flush()
"#
        )
    }

    fn voice(directory: &std::path::Path) -> PiperConfig {
        let model = directory.join("voice.onnx");
        let config = directory.join("voice.onnx.json");
        std::fs::write(&model, b"").unwrap();
        std::fs::write(&config, br#"{"phoneme_type": "espeak"}"#).unwrap();
        PiperConfig::new("piper", model, config)
    }

    fn start(
        directory: &std::path::Path,
        script: &str,
        timeout: Duration,
    ) -> Result<PiperWorker, SynthesisError> {
        PiperWorker::start_with(
            voice(directory),
            "python3".into(),
            script,
            timeout,
            Duration::from_millis(500),
        )
    }

    fn say(worker: &mut PiperWorker, text: &str) -> Result<SynthesisResult, SynthesisError> {
        let generation = AtomicU64::new(1);
        worker.synthesize(
            &SynthesisRequest {
                utterance_id: 1,
                generation: 1,
                text: text.into(),
            },
            &generation,
        )
    }

    fn process_exists(pid: u32) -> bool {
        std::path::Path::new(&format!("/proc/{pid}")).exists()
    }

    #[test]
    fn worker_loads_once_then_speaks_each_sentence() {
        let directory = tempfile::tempdir().unwrap();
        let mut worker = start(
            directory.path(),
            &fake_worker("", ""),
            Duration::from_secs(5),
        )
        .unwrap();
        for text in ["One.", "Two two.", "$(not a shell command)"] {
            assert_eq!(
                say(&mut worker, text).unwrap(),
                SynthesisResult::Audio(format!("RIFF-fake-{}", text.len()).into_bytes())
            );
        }
    }

    #[test]
    fn startup_fails_when_the_voice_does_not_load_in_time() {
        let directory = tempfile::tempdir().unwrap();
        let started = Instant::now();
        let error = start(
            directory.path(),
            &fake_worker("time.sleep(30)", ""),
            Duration::from_millis(300),
        )
        .err()
        .unwrap();
        assert!(
            matches!(error, SynthesisError::WorkerStartTimedOut(_)),
            "{error}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the stuck worker was killed"
        );
    }

    #[test]
    fn startup_reports_why_the_voice_failed_to_load() {
        let directory = tempfile::tempdir().unwrap();
        let script =
            r#"import sys; sys.stdout.write('{"error": "FileNotFoundError: no voice"}\n')"#;
        let error = start(directory.path(), script, Duration::from_secs(5))
            .err()
            .unwrap();
        assert_eq!(
            error.to_string(),
            "Piper could not load the voice: FileNotFoundError: no voice"
        );
    }

    #[test]
    fn startup_fails_when_the_worker_exits_before_it_is_ready() {
        let directory = tempfile::tempdir().unwrap();
        let error = start(
            directory.path(),
            "import sys; sys.exit(3)",
            Duration::from_secs(5),
        )
        .err()
        .unwrap();
        assert!(
            matches!(
                error,
                SynthesisError::WorkerExitedBeforeReady { code: Some(3), .. }
            ),
            "{error}"
        );
    }

    #[test]
    fn startup_refuses_a_missing_voice_without_starting_python() {
        let directory = tempfile::tempdir().unwrap();
        let config = PiperConfig::new(
            "piper",
            directory.path().join("missing.onnx"),
            directory.path().join("missing.onnx.json"),
        );
        assert!(matches!(
            PiperWorker::start(config),
            Err(SynthesisError::MissingModel(_))
        ));
    }

    #[test]
    fn a_worker_that_crashes_mid_session_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_worker("", "    if count == 2: sys.exit(1)");
        let mut worker = start(directory.path(), &script, Duration::from_secs(5)).unwrap();
        assert!(say(&mut worker, "First.").is_ok());
        let error = say(&mut worker, "Second.").unwrap_err();
        assert!(matches!(error, SynthesisError::WorkerStopped), "{error}");
        assert_eq!(error.failure_class(), "worker_stopped");
    }

    #[test]
    fn a_sentence_that_takes_too_long_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_worker("", "    time.sleep(3)");
        let mut worker = start(directory.path(), &script, Duration::from_secs(5)).unwrap();
        let error = say(&mut worker, "Slow.").unwrap_err();
        assert!(
            matches!(error, SynthesisError::WorkerTimedOut(_)),
            "{error}"
        );
    }

    #[test]
    fn a_failed_sentence_reports_only_the_error_class() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_worker(
            "",
            "    out.write(json.dumps({'id': request['id'], 'error': 'ValueError'}).encode() + b'\\n'); out.flush(); continue",
        );
        let mut worker = start(directory.path(), &script, Duration::from_secs(5)).unwrap();
        let error = say(&mut worker, "private sentence").unwrap_err();
        assert_eq!(
            error.to_string(),
            "Piper failed to speak a sentence (ValueError)"
        );
        assert!(!error.to_string().contains("private"));
    }

    #[test]
    fn a_cancelled_sentence_is_discarded_and_the_voice_stays_loaded() {
        let directory = tempfile::tempdir().unwrap();
        let mut worker = start(
            directory.path(),
            &fake_worker("", ""),
            Duration::from_secs(5),
        )
        .unwrap();
        let generation = AtomicU64::new(2);
        let stale = SynthesisRequest {
            utterance_id: 1,
            generation: 1,
            text: "Cancelled.".into(),
        };
        assert_eq!(
            worker.synthesize(&stale, &generation).unwrap(),
            SynthesisResult::Cancelled
        );
        assert!(matches!(
            say(&mut worker, "Next."),
            Ok(SynthesisResult::Audio(_))
        ));
    }

    #[test]
    fn dropping_the_worker_stops_its_process() {
        let directory = tempfile::tempdir().unwrap();
        let worker = start(
            directory.path(),
            &fake_worker("", ""),
            Duration::from_secs(5),
        )
        .unwrap();
        let pid = worker.process_id();
        assert!(process_exists(pid));
        drop(worker);
        assert!(!process_exists(pid));
    }

    #[test]
    fn a_worker_that_ignores_its_closed_input_is_killed() {
        let directory = tempfile::tempdir().unwrap();
        let script = fake_worker("", "").replace(
            "for line in sys.stdin.buffer:",
            "sys.stdin.close()\nwhile True: time.sleep(1)\nfor line in []:",
        );
        let worker = start(directory.path(), &script, Duration::from_secs(5)).unwrap();
        let pid = worker.process_id();
        drop(worker);
        assert!(!process_exists(pid));
    }

    #[test]
    fn piper_python_prefers_the_python_next_to_piper() {
        let directory = tempfile::tempdir().unwrap();
        let piper = directory.path().join("piper");
        std::fs::write(&piper, b"").unwrap();
        assert_eq!(piper_python(piper.as_os_str()), PathBuf::from("python3"));
        std::fs::write(directory.path().join("python3"), b"").unwrap();
        assert_eq!(
            piper_python(piper.as_os_str()),
            directory.path().join("python3")
        );
    }

    /// Real Piper and the real HAL voice (`cargo test -- --ignored`).
    #[test]
    #[ignore = "needs piper-tts and local-data/piper/hal"]
    fn real_piper_worker_speaks_with_the_hal_voice() {
        let config = PiperConfig::from_environment();
        let started = Instant::now();
        let mut worker = PiperWorker::start(config).unwrap();
        let loaded = started.elapsed();
        let started = Instant::now();
        let SynthesisResult::Audio(wav) = say(&mut worker, "The sky is blue.").unwrap() else {
            panic!("not cancelled");
        };
        let sentence = started.elapsed();
        assert!(wav.starts_with(b"RIFF"));
        let duration = crate::speak::playback::wav_duration(&wav).unwrap();
        assert!(duration > Duration::from_millis(500), "{duration:?}");
        eprintln!("loaded in {loaded:?}; one sentence in {sentence:?} for {duration:?} of audio");
    }

    fn voice_with_config(directory: &std::path::Path, config: &str) -> PiperConfig {
        let model = directory.join("zh_CN-chaowen-medium.onnx");
        let config_path = directory.join("zh_CN-chaowen-medium.onnx.json");
        std::fs::write(&model, b"").unwrap();
        std::fs::write(&config_path, config).unwrap();
        PiperConfig::new("piper", model, config_path)
    }

    #[test]
    fn pinyin_voices_are_refused_until_their_pronunciation_model_is_local() {
        let directory = tempfile::tempdir().unwrap();
        let voice = voice_with_config(directory.path(), r#"{"phoneme_type": "pinyin"}"#);
        let expected = directory.path().join("g2pW");
        assert_eq!(pronunciation_model_dir(&voice), Some(expected.clone()));
        assert!(matches!(
            check_voice_is_offline(&voice),
            Err(SynthesisError::MissingPronunciationModel(path)) if path == expected
        ));

        std::fs::create_dir(&expected).unwrap();
        std::fs::write(expected.join("g2pw.onnx"), b"").unwrap();
        assert!(check_voice_is_offline(&voice).is_ok());
    }

    #[test]
    fn espeak_voices_need_no_pronunciation_model() {
        let directory = tempfile::tempdir().unwrap();
        for config in [
            r#"{"phoneme_type": "espeak", "espeak": {"voice": "cmn"}}"#,
            r#"{"espeak": {"voice": "en-us"}}"#,
            "not json",
        ] {
            let voice = voice_with_config(directory.path(), config);
            assert_eq!(pronunciation_model_dir(&voice), None, "{config}");
            assert!(check_voice_is_offline(&voice).is_ok());
        }
    }

    #[test]
    fn generation_check_rejects_an_obsolete_request() {
        let generation = AtomicU64::new(4);
        assert!(!generation_changed(4, &generation));
        generation.store(5, Ordering::Release);
        assert!(generation_changed(4, &generation));
    }

    #[test]
    fn explicit_config_keeps_command_and_paths_literal() {
        let config = PiperConfig::new(
            OsString::from("/opt/piper/bin/piper"),
            PathBuf::from("a model.onnx"),
            PathBuf::from("a model.onnx.json"),
        );
        assert_eq!(config.command(), "/opt/piper/bin/piper");
        assert_eq!(config.model_path(), PathBuf::from("a model.onnx"));
        assert_eq!(config.config_path(), PathBuf::from("a model.onnx.json"));
    }

    #[test]
    fn synthesis_request_retains_text_as_data() {
        let request = SynthesisRequest {
            utterance_id: 12,
            generation: 3,
            text: "$(not a shell command)".into(),
        };
        assert_eq!(request.text, "$(not a shell command)");
    }
}
