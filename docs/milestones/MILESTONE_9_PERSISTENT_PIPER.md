# Milestone 9: Keep Piper running

> Status: in progress — implemented on branch `response-latency`, awaiting
> owner review and a Pi measurement run.
>
> Date / owner: 2026-12-02, Sam. Follows Milestone 8 (Pi voice latency).

## 1. Objective

Piper loads the voice once, when voice mode starts, and speaks every sentence
with that already-loaded voice.

## 2. Why the capability is needed

Independence started a new Piper program for every sentence. Measured on the
laptop with the HAL voice:

| | Per sentence |
| --- | --- |
| New Piper program (before) | 1.1–2.3 s |
| Voice already loaded | 0.03–0.07 s |

Almost all of that time was starting Python, importing Piper, and loading the
voice. Milestone 8 measured 3.0–3.8 s of Piper time before the first audio on
the Pi.

## 3. Scope

- `tools/piper_worker.py` (new): loads one voice with Piper's `PiperVoice`,
  speaks a warm-up word (Chinese for pinyin voices, so g2pW loads now), then
  answers one JSON request per line on stdin with a header line and WAV bytes
  on stdout. Ignores Ctrl-C; exits when stdin closes. Never logs text.
- `src/speak/tts.rs`: `PiperWorker` replaces `PiperCli`. The worker script is
  embedded with `include_str!` and run as `python -P -c`, where Python is the
  `python3`/`python` next to the Piper command, else `python3`.
- `src/speak/worker.rs`: `SpeechService` starts the worker before its thread
  and fails to start if Piper does not load (`SpeechStartError`).
  `SpeechOutcome::SynthesisFailed` carries a fixed failure label.
- `src/app.rs`: a synthesis failure ends voice mode with
  `AppError::SpeechFailed`.
- `scripts/run-raspberry-pi-hailo.sh --check`: a "Piper's Python" line.
- Docs: README, LEARNING, logging, voice and language, Pi guide.

Preserved: sentence streaming, playback cancellation, the g2pW download
protection (checked at startup and before every sentence), output-device
selection, and no audio or text on disk.

## 4. Explicitly excluded work

- Making a Hailo failure fatal (today it shows and speaks a warning).
- Rust-native speech, other speech engines, or changing voices.
- Streaming audio within a sentence.
- Restarting a failed worker or a fallback to one Piper per sentence.

## 5. Expected behavior

- **Startup:** voice mode waits up to 10 s for the voice to load, then shows
  "Voice mode is ready". If Piper is missing, the voice is missing, or Python
  is older than 3.11, startup stops with an error saying which.
- **Each sentence:** sent to the running worker; if the worker crashes,
  reports an error, or takes more than 5 s, Independence stops with an error.
- **Escape / a new press:** playback stops immediately as before. A sentence
  being prepared at that moment finishes and is discarded.
- **Quit or crash:** the worker's stdin closes and it exits; if it is still
  running after 2 s it is killed. If Independence is killed, the operating
  system closes stdin and the worker exits.

## 6. Security and privacy review

- No new network path or port: stdin/stdout pipes only.
- Less on disk than before: Piper's `--output-file -` wrote each answer to a
  temporary WAV file; the worker builds WAV in memory.
- Text is never logged. Worker stderr is discarded (Piper diagnostics could
  include text). Per-sentence errors report only the exception class. Voice
  load errors are shown in full because they happen before any user text.
- `python -P` keeps the voice folder (the worker's working directory) off the
  import path, so a stray `.py` file there is never imported.
- The worker is a local process with the same user's permissions, as Piper
  was before; it lives exactly as long as speech does.

## 7. Verification

Run on the laptop (2026-12-02):

- `cargo test`: 242 passed, 0 failed, 5 ignored; `cargo clippy --all-targets`
  clean; `cargo fmt --check` clean.
- `cargo test speak::tts -- --ignored`: real Piper 1.8.0 with HAL loaded in
  1.13 s and spoke "The sky is blue." in 33 ms.
- `python3 -m unittest tools/tests/test_piper_worker.py
  tools/tests/test_pi_hailo_shell_scripts.py tools/tests/test_hailo_vlm_bridge.py`.

Not yet tested: a full voice session (laptop or Pi), the Pi's load and
sentence times, and pinyin voices with real g2pW.

**Pi run:** `scripts/run-raspberry-pi-hailo.sh --check`, then a voice session
with three questions, one Escape mid-answer, and Ctrl-C to quit. Compare
`piper.synthesis` durations with Milestone 8's 3.0–3.8 s, read
`piper_worker_ready load_ms`, and confirm `pgrep -f piper_worker` finds nothing
after exit.

## 8. Addendum: timing waterfall (owner request, 2026-12-02)

Every voice request that reached the model now ends with a coloured waterfall
(hear / model / speak rows from ENTER release; ◆ sentence ready; │ sentence
boundary; ··· speech waiting, with the cause; ✕ cancel or failure). Always on,
printed per request, no session summary, no text line.

- `src/telemetry.rs`: `Interaction::mark_each` (repeated milestones, written
  to telemetry as `repeated_milestones_ms`), `Interaction::on_complete`, and
  a public `Timeline` snapshot given to the hook at completion.
- `src/app.rs`: marks `answer.sentence_ready` per streamed sentence; each
  voice draft's interaction prints the waterfall when it completes.
- `src/waterfall.rs` (new): pure rendering, sized to the terminal width.
- `src/interface.rs`: `timings()`, dimmed in a terminal.

Privacy: timings, stage names, photo count, and ENTER hold time only.

Tested: 8 rendering tests (answer, Piper-caused gap, cancel, failure, never
reached the model, narrow/wide terminals, axis steps, very short request) and
one voice-runtime test that the chart prints only after the answer is spoken.
Not yet seen in a real voice session.

### Revision (owner request, 2026-12-02)

- One row per model: `whisper`, `model`, `piper`, `speaker`. The model row
  shows ░ loading (Ollama's `load_duration`), █ "processing" (renamed from
  "reading"/"thinking"; "processing + photo" with a photo), ▒ writing.
- "First words" is measured from releasing ENTER to the first audio (owner
  decision after trying "after Whisper").
- Laptop (Ollama) voice mode warms the model up at startup (system message
  only, one token; fatal if it fails), sends `keep_alive: -1` with every
  request, and unloads the model when voice mode ends. Verified against the
  local Ollama: the warm-up loaded `qwen3-vl:4b-instruct` in 4.3 s and kept
  it loaded; the unload request returned `done_reason: unload`.

### Removed: live partial transcription (owner request, 2026-12-02)

The laptop and `raspberry-pi` profiles re-transcribed the recording every
750 ms while ENTER was held. Those partial transcripts were no longer shown
or logged anywhere, so the work only competed for the CPU with the real
transcription. It is removed entirely: the 750 ms tick, recording snapshots
(`DictationEvent::RecordingSnapshot*`, `RecordingHandle::snapshot`, the
capture thread's snapshot command), partial recognition workers and events,
`TranscriptionKind::Partial`, and the `live_partial_transcription` profile
setting. Whisper now runs once, after release, on every device. Tests: the
two partial-transcription tests were removed; one now checks that nothing is
transcribed while ENTER is held and Whisper runs exactly once after release.

## 9. Owner decisions (2026-12-02)

1. A Piper failure at startup or while running stops Independence.
2. No restart and no per-sentence fallback.
3. Timeouts: 10 s to load, 5 s per sentence (not yet measured on the Pi).
4. Python over Rust-native speech for now; revisit Rust-native speech with
   the phone/bootable-image ideas.
