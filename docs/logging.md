# Terminal interface and diagnostics

Independence has two deliberately separate output paths.

## Terminal interface

The application writes its user interface to standard output. This is the
place for answers, accepted final voice transcripts, ready/listening/thinking
status, camera/device information, instructions, and actionable errors.

It does not contain timestamps, Rust module names, log levels, interaction
IDs, worker events, or timing spans. Text displayed here is not input to the
speech engine; voice output is separately authorized and queued after the
controller accepts an answer.

Terminal scrollback and redirected standard output can still retain displayed
conversation text. This is an operating-system/terminal limitation, not a
promise of secure display erasure.

## Diagnostic logging

Diagnostics are for development, not ordinary use. They are disabled by
default. To enable them, set `INDEPENDENCE_LOG` to exactly one of the four
supported levels:

- `error`
- `warn`
- `info`
- `debug`

Diagnostics write to standard error, so they can be captured separately from
the interface. For example:

```bash
mkdir -p local-data/logs
INDEPENDENCE_LOG=debug cargo run -- --voice \
  2>local-data/logs/independence-development.log
```

`trace` is intentionally unsupported. Independence filters dependency trace
noise rather than treating it as a user interface or as a safe debugging
channel.

At every supported level, diagnostics may include component names, operation
names, lifecycle events, durations, stable IDs, error classifications, model
identifiers, and hardware/backend metadata. They must never include user or
assistant text, transcripts, prompts, model responses, tool arguments or
results, memory/evidence contents, image descriptions, or audio/visual data.
When a failure could contain arbitrary external text, the diagnostic records a
stable failure class rather than the raw error wording.

## Structured telemetry

`INDEPENDENCE_TELEMETRY_JSONL` remains a separate, opt-in structured timing
stream. It uses its existing redaction layer and never intentionally records
conversation or media content. For example:

```bash
mkdir -p local-data/telemetry
INDEPENDENCE_TELEMETRY_JSONL=local-data/telemetry/independence.jsonl \
  cargo run
```

Read one compact interaction summary with:

```bash
jq -c 'select(.record_type == "interaction_summary") |
  {interaction_id, outcome, duration_ms, stages: [.state.stages[] | {operation, outcome, duration_ms}]}' \
  local-data/telemetry/independence.jsonl
```

Telemetry and diagnostic files are development artifacts. They are not
encrypted, rotated, or an archive of conversations.

## Pi launcher logs

`scripts/run-raspberry-pi-hailo.sh` writes Independence diagnostics to
`local-data/logs/raspberry-pi-hailo-<time>.log` (default level `debug`) and
the Hailo bridge's own output to `local-data/logs/hailo-bridge-<time>.log`.
The bridge log contains its startup/health messages and bounded failure
reasons, not prompts, images, or answers.

## Hailo bridge request metrics

Every generation adds one line to the bridge log, for example:

```text
Hailo VLM request: outcome=completed lock_wait_ms=0 context_tokens_before=0 prompt_tokens=439 output_tokens=38 time_to_first_token_ms=1820 generation_ms=9400 tokens_per_second=4.88 hit_token_cap=no
```

| Field | Meaning |
| --- | --- |
| `outcome` | `completed`, or `aborted` when the client hung up mid-answer |
| `lock_wait_ms` | Time waiting for a previous generation to release the Hailo |
| `context_tokens_before` | Tokens already in context before this request (0: every request starts empty) |
| `prompt_tokens` | Tokens read for this request (system prompt, history, question, 144 per image) |
| `output_tokens` | Tokens generated |
| `time_to_first_token_ms` | Reading the prompt (and image) until the first token |
| `tokens_per_second` | Generation speed after the first token |
| `hit_token_cap` | Whether the answer was cut off by `--max-generated-tokens` |

The same fields appear as `generation_*` in the optional JSONL telemetry.
Counts reveal roughly how long a question or answer was; no text is recorded.

## Voice language setup

At voice startup, one `voice_language_configured` line records the Whisper
language code (`en`, `es`, `auto`, …) and the *file names* of the Whisper
model and Piper voice, without their directories. It is configuration only:
no audio, transcript, or answer text. If a non-English language is paired with
an English-only Whisper model, the first transcription fails with
`failure_class=english_only_model` (normally the launch refuses this first).

When the voice has a persona file, a `voice_persona` process event is logged
and the terminal shows `Voice persona: <file name>`. The persona's text is
never logged or shown; it goes only into the system message sent to the
local model. See [voice and language](voice-and-language.md#a-personality-for-a-voice).

## Choosing a voice

When `--language`, `--region` or `--voice-name` chose the voice, a
`voice_chosen` process event is logged and the terminal shows `Voice: <name>
(<language>, <region>), Whisper listening for <code>`. Only the voice's file
name and language codes appear; the persona's text never does.

## Headsets

When a known headset is detected at voice startup, a `headset` process event
is logged and the terminal shows `Headset: <model name>, using its …`. When
its buttons open, `headset_controls` shows how its talk button works. Each
volume press logs `headset_volume` and shows `Headset volume: <percent>`.
`headset_buttons_unavailable` (usually the permission rule is missing),
`headset_volume_unavailable`, and `headset_volume_restore_failed` are
warnings. Only event names are logged: no device paths, serial numbers, or
audio. See [headsets](headsets.md).

Cancelling plays a short built-in sound. The speech worker logs `cue_ready`
instead of `synthesis_started` for it (it never reaches Piper), then the usual
playback events; `cue_unavailable` means the sound could not be made and
cancelling stays silent.

## Timing waterfall

After every voice request that reached the model, Independence prints a
chart of where the time went, one row per model, measured from ENTER
release:

```text
⏱ held 3.2s · 1 photo   ░ loading  █ processing + photo  ▒ writing  ◆ sentence
           0s     1s      2s      3s      4s      5s     6s      7s      8s      9s      10s
  whisper  ░███████████
  model               ░░░░░░░░░███▒▒▒▒▒▒◆▒▒▒▒▒▒▒▒▒◆▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒▒◆▒
  piper                                 ██        █                 █
  speaker                                ▓▓▓▓▓▓▓▓▓▓▓▓│▓▓▓▓▓▓▓▓······▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓
                                                              ↑ waited 0.8s for the model
                                         ▲ first words 3.9s after release               ▲ done 10.0s
```

- **whisper**: transcribing the recording (`whisper.final.recognition`); ░
  while Whisper loads its model (`whisper.context.load`, first question only).
- **model**: from the request until the answer finished. ░ is loading the
  model (Ollama's reported `load_duration`; normally empty, because voice mode
  loads it at startup), █ is processing the question until the first text
  ("processing + photo" when a photo was sent: the photo is processed too, so
  it takes longer), ▒ is writing, ◆ marks each sentence becoming ready.
- **piper**: each sentence's synthesis (`piper.synthesis`).
- **speaker**: each sentence's playback, │ between back-to-back sentences,
  ··· where speech paused. The longest pause is explained: "waited for the
  model" if the next sentence was not ready yet, "waited for Piper" if it was.
- **first words** and **done** are measured from releasing ENTER: first words
  is the whole wait until you hear the answer begin.
- ✕ marks a cancel or failure; nothing is drawn after it.

It is drawn from the interaction timeline that telemetry records (each
sentence-ready time is the repeated milestone `answer.sentence_ready`), so
the chart and `INDEPENDENCE_TELEMETRY_JSONL` agree. It contains only timings,
the photo count, and how long ENTER was held. It is always on and never
spoken. In a terminal each part has a colour (whisper cyan, loading grey,
processing yellow, writing magenta, ◆ bright white, piper blue, speaker green,
waiting and ✕ red, axis and labels dim); with `NO_COLOR` set or output not a
terminal it is plain text.

## Model warm-up (laptop, Ollama)

Voice mode with the Ollama backend sends one warm-up request at startup: only
the fixed voice system message, asking for one token, so Ollama loads the
model and caches that prompt before "Voice mode is ready". A
`model_warmed_up` line (and `ollama.warm_up` telemetry) records `load_ms`
(Ollama's model load) and `warm_up_ms`. If it fails, voice mode does not
start. Every request asks Ollama to keep the model loaded (`keep_alive: -1`)
while Independence runs; when voice mode ends, `model_unload`
(`ollama.unload`) records unloading it. If Independence is killed instead of
quitting, Ollama keeps the model loaded until it is restarted or told
otherwise (`ollama stop <model>`). The Hailo bridge loads its model before it
starts serving, so it gets no warm-up request and is never sent these fields.

## Piper worker

Piper runs as one long-lived local process. At startup a `piper_worker_ready`
line (and `piper.worker.start` telemetry) records `load_ms` (loading the voice
and speaking one warm-up word) and `startup_ms` (including starting Python).
`piper_worker_stopped` is logged when speech shuts down. Each sentence still
reports the `piper.synthesis` stage. A failure carries a stable
`failure_class`, never the sentence text, and stops voice mode:

| `failure_class` | Meaning |
| --- | --- |
| `voice_load_failed` | Piper could not load the voice (the reason is shown; no user text exists yet) |
| `worker_exited_before_ready` | Piper's Python exited during startup (Piper missing, or Python older than 3.11) |
| `worker_start_timed_out` | The voice did not load within 10 s |
| `worker_stopped` | The worker exited while running |
| `sentence_timed_out` | One sentence took longer than 5 s |
| `synthesis_failed` | Piper raised an error on a sentence (only the error class is reported) |
| `worker_protocol` | The worker sent something unexpected |

## Voice capture outcomes

Each voice recording reports how it ended through the
`microphone.capture.lifecycle` and `microphone.recording` telemetry events.
The outcome is one of `completed`, `cancelled`, `too_short`, or `failed`. A
failure always carries a stable `failure_class`, never audio or transcript
text:

| `failure_class` | Meaning |
| --- | --- |
| `device_unavailable` | The microphone could not be found, configured, opened, or started |
| `stream_error` | The platform audio stream reported an error while recording |
| `dropped_frames` | The capture thread fell more than two seconds behind the audio callback; `dropped_frames` gives the count |
| `buffer_overflow` | The recording exceeded the bounded in-memory limit |
| `invalid_audio` | The audio was empty, silent, or contained invalid samples |
| `lock_poisoned` | A shared error slot was poisoned by a panicking thread |

`too_short` (with `recorded_ms`) means the press held less than 300 ms of
audio. It is guidance for the person, not a device failure, and Whisper is not
run.

"Listening...", "Transcribing...", and "Asking the local model..." are
terminal status lines and are never
spoken. Whisper runs once, after ENTER is released; nothing is transcribed
while it is held.
