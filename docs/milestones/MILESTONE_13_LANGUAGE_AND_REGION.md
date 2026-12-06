# Milestone 13: choose a language and regional voice

> Status: awaiting owner approval (manual steps 3–5 pending)
>
> Date / owner: 2026-12-06, Sam. Decisions approved in conversation:
>
> - `--language <code>` plus `--region <code>`, not one switch per language;
> - with several matching voices and no region, stop and list them rather
>   than pick one;
> - the choosing lives in Independence itself, because Independence is
>   meant to become configurable by talking to it ("let's start the Spanish
>   tutor" → "Spain or Mexico?");
> - no laptop launcher script for now: a `scripts/run-laptop.sh` was built
>   and then dropped as unnecessary, since `cargo run` has every option.

## 1. Objective

Voice mode can be started by language and region instead of file paths:

```bash
cargo run -- --voice --language es --region MX           # Mexican Spanish
cargo run -- --voices                                    # what is installed
cargo run -- --voice --language es --region MX --check   # what it would use
```

## 2. Why the capability is needed

Practising Spanish meant typing three file paths and flags, and picking the
wrong Whisper model was easy. Languages come in regional versions, and Piper
voices are already named and labelled that way (`es_MX`, `es_ES`). The
longer-term goal is choosing these by voice; the choice therefore needs to
be a function inside Independence that can answer "chosen" or "ask: Spain or
Mexico?", not shell code.

## 3. Scope

- **`src/voices.rs` (new):** reads the installed voices from their own
  settings files (`local-data/piper/*/*.onnx.json`, `language.code` and
  `name_english`; `INDEPENDENCE_VOICES_DIR` overrides the folder) and
  chooses one. The result is `Chosen`, `Ask { detail: Region | Name,
  options }`, or `Missing { installed }`. It never guesses.
- **`--voice` options:**
  - `--language <code or name>`: what you speak and hear. It chooses the
    voice, Whisper's language, and, unless a Whisper model was given, the
    multilingual `ggml-base.bin` for languages other than English.
  - `--region <code>`: which regional voice.
  - `--voice-name <name>`: one voice by file or folder name. It is not
    `--voice`, which already means voice mode.
  - `--check`: show what voice mode would use (voice, persona, Whisper model
    and language, model name) and whether those files exist; start nothing.
- **Precedence:** `--whisper-language` and `--whisper-model` still win, e.g.
  `--language es --region MX --whisper-language auto` for a mixed session.
  The new options beat environment variables, like every flag.
  `--tts-model` with `--language` sets only Whisper. `--tts-model` with
  `--region` or `--voice-name` is refused as two voice choices.
- **`--voices` (new command):** lists installed voices, what each speaks,
  whether it has a persona, and the shortest options that choose it.
- **Startup line:** `Voice: es_MX-claude-high (Spanish, MX), Whisper
  listening for es`.
- Docs: README quick start, `docs/voice-and-language.md`, `docs/logging.md`,
  `LEARNING.md`, milestone history.

Preserved: every existing flag and environment variable behaves as before.
`--whisper-language es` alone still reports the English-only default model
instead of replacing it.

## 4. Explicitly excluded work

- Choosing or switching voices by talking, or while voice mode runs.
- Activities such as "tutor" as their own setting (today the persona belongs
  to the voice file).
- Downloading voices or models; a remembered default region.
- A laptop launcher script (built, then dropped by the owner).
- Using the options on the Pi launcher (it can pass them later).
- Log files.

## 5. Expected behavior

- **One voice matches:** it is used, and the startup line names it.
- **Several regions match:** `Which voice? Voices installed for Spanish (es):
  ES es_ES-davefx-medium, MX es_MX-claude-high. Choose one with --region ES
  or --region MX`. Nothing starts.
- **Same region, several voices:** the same, with `--voice-name` choices.
- **Nothing matches:** what is installed for that language (or at all), and
  a pointer to the download instructions.
- **`--language auto`, an unknown language, a bad region or voice name:**
  refused when the options are read.

## 6. Implementation boundaries

- `voices.rs` is pure apart from reading the settings folder. `choose` takes
  the list, so it is testable without files.
- `profile.rs` calls it during resolution (`choose_voice`). An unresolved
  choice is `ProfileError::VoiceChoice(Box<VoiceChoice>)`, kept as data for a
  future spoken question.
- `serde_json` (already a dependency) reads the settings. Only
  `language.code` and `language.name_english` are used.
- `LaunchCommand::Voice` now boxes its options (lint: the enum got large).

## 7. Security and privacy threat review

- **Files read:** voice settings files in the voices folder, parsed as data;
  malformed or unlabelled ones are skipped, and control characters in names
  are dropped. `--voice-name` accepts only letters, digits, `-`, `_` and `.`,
  so it cannot name a path. `--check` reads only file existence.
- **Network:** none added. Nothing is downloaded.
- **Persona text** is never printed or logged; only its file name.
- **Logging:** only the `voice_chosen` event name and, on screen, the
  voice's file name and language codes.
- Review complete for this scope; no unresolved owner approvals.
  [Checklist](../security/REVIEW_CHECKLIST.md).

## 8. Automated tests

- `voices.rs`:
  - both code styles (`es_MX`, `en-us`);
  - malformed and unlabelled settings skipped;
  - language and region choose;
  - several regions ask for a region; a shared region asks for a name;
  - a name (file or folder) chooses;
  - one voice needs no region;
  - nothing matching lists what is installed;
  - the shortest options per voice;
  - region and name validation.
- `profile.rs`:
  - the chosen voice, config, persona path, Whisper language and multilingual
    model, beating the environment;
  - ambiguity as a `VoiceChoice::Ask`;
  - `--whisper-language`/model still winning;
  - a voice name setting the language;
  - `--tts-model` with a language, and with a region;
  - no options meaning no change.
- `launch.rs`: parsing, rejections, `--check`, `--voices`.

## 9. Manual verification procedure

On the laptop with Ollama running:

1. `cargo run -- --voices`: the installed voices and their options.
2. `cargo run -- --voice --language es`: "Which voice?" with MX and ES.
3. `cargo run -- --voice --language es --region MX`: shows `Voice:
   es_MX-claude-high (Spanish, MX), Whisper listening for es` and the
   persona, and answers in Spanish through the EarPods.
4. `cargo run -- --voice`: English with HAL, as before.
5. `cargo run -- --voice --language es --region MX --whisper-language auto`:
   the Mexican voice, with Whisper detecting each recording.

## 10. Acceptance criteria

- One command starts English or regional Spanish voice mode.
- Ambiguous and missing choices stop before anything loads, naming the
  options to add.
- Without the new options, behavior is unchanged.
- No downloads and no new network access.

## 11. Documentation updates

`README.md` (quick start), `docs/voice-and-language.md`, `docs/logging.md`,
`LEARNING.md`, `docs/milestones/README.md`.

## 12. Completion report

**Files changed:**

- new: `src/voices.rs`;
- changed: `src/launch.rs` (options, `--voices`, boxed options),
  `src/profile.rs` (`choose_voice`, precedence), `src/app.rs` (`--check`,
  `--voices`, the startup line), `src/interface.rs`, `src/main.rs`,
  `src/lib.rs`;
- docs: the files above and this spec.

**Run (2026-12-06, Framework Laptop 16):**

- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`: pass (303 library tests).
- `independence --voices` on the real voices folder: Spain and Mexico
  Spanish (both with personas) choose with `--language es --region ES/MX`;
  HAL and Patrick Stewart with `--voice-name`.
- `independence --voice --check`:
  - `--language es --region MX` → `es_MX-claude-high`, `ggml-base.bin`,
    `es`, persona found;
  - `--language spanish --region es` → the Spain voice;
  - `--voice-name patrick-stewart` → English Whisper;
  - `--language es` → "Which voice? … --region ES or --region MX";
  - `--language es --region MX --whisper-language auto` → `auto` with the
    multilingual model;
  - `--region MX --tts-model …` → refused;
  - `--whisper-language es` alone → the existing English-only error,
    unchanged.

**Pending (owner):** manual steps 3–5 (a real Spanish conversation, English as
before, the mixed session).

**Known limits:** one Whisper model size per language (`ggml-base`); no
remembered default region; the voice is fixed for the session.

**Owner approvals:** none outstanding.
