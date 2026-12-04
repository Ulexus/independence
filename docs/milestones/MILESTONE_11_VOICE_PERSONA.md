# Milestone 11: A personality that travels with a voice

> Status: implemented on branch `voice-persona`, awaiting owner review and a
> spoken test.
>
> Date / owner: 2026-12-03, Sam. Plan approved in conversation the same day.

## 1. Objective

A Piper voice may have a persona file next to it. When that voice is chosen,
voice mode adds the file's text to the system message, so the model talks in
that character while remaining a teacher and learning companion.

## 2. Why

The owner added a second English voice and wanted the answers, not just the
sound, to match it. Tying the persona to the voice file means one setting
(the voice) selects both, the same way the voice already brings its
`.onnx.json`.

## 3. Scope

- `src/think/persona.rs` (new): `persona_path_for_voice` (`name.onnx` →
  `name.persona.txt`) and `read_voice_persona` (missing or blank → none;
  more than 2,048 bytes, not UTF-8, or not a regular file → error naming the
  file only).
- `src/think/mod.rs`: `voice_instructions(persona)` builds teacher guidance,
  then the persona, then the spoken-answer rules.
- `src/profile.rs`: `ResolvedVoiceProfile::voice_persona`, resolved from the
  chosen voice path (no file access during profile resolution).
- `src/app.rs`: reads the persona before the model client, camera, or audio
  start; a bad file stops the launch (`AppError::VoicePersona`).
- `src/interface.rs`: shows `Voice persona: <file name>`.
- Docs: voice and language, logging, LEARNING, README.

Unchanged: typed mode and `--dictate` (no voice, so no persona), the Hailo
bridge, the Pi launcher (it already passes the voice path), every voice
without a persona file.

## 4. Excluded

Personas for typed mode; switching persona during a session; any persona text
in the repository (the owner's persona lives in `local-data/`, which is not
committed); a launcher `--check` for the persona file.

## 5. Expected behavior

| Situation | Result |
| --- | --- |
| No persona file | Same system message as before. |
| Blank file | Treated as no persona. |
| Valid file | Persona added; startup shows its file name. |
| Over 2,048 bytes, not UTF-8, unreadable, or a directory | Launch stops with an error naming the file. |

How well the model follows the persona is model behavior, not something the
application enforces. The token cap still bounds every answer.

## 6. Security and privacy

- The persona is owner-written configuration read from local disk; it is
  sent only to the already-configured local model, as part of the system
  message. No new network path, storage, or data.
- Its text is never logged, shown, or included in an error; only its file
  name is (consistent with how the voice and Whisper model are logged).
- The size limit keeps a stray large file from slowing every Pi request.
- A persona can ask the model to behave badly; so can any edit to
  `teacher.txt`. It is trusted at the same level as the owner's other local
  configuration.
- Personas of real people: the owner's Patrick Stewart persona tells the
  model not to invent memories, opinions or events from his life and to say
  it is Independence speaking in his style if asked. Fan-made voices of real
  people are for private use only and should not ship in a product.

## 7. Verification

Laptop, 2026-12-03: `cargo test` (264 passed, 7 ignored; new tests cover
path derivation, missing/blank/limit/too long/non-UTF-8/directory files, and
prompt ordering), `cargo clippy --all-targets` and `cargo fmt --check` clean.

Spanish tutor persona (`es_ES-davefx-medium`), sent to the laptop's
`qwen3-vl:4b-instruct` with the same system message Independence builds,
four typed questions: every answer was in Spanish, including for an English
question; "yo es estudiante" was corrected; "al playa" was not.

Not yet done: a spoken session with either persona. **Manual check:**

```bash
cargo run -- --voice --input terminal \
  --tts-model local-data/piper/patrick-stewart/en_US-patrick-stewart-medium.onnx
```

Startup should show `Voice persona: en_US-patrick-stewart-medium.persona.txt`.
Ask "who are you?" and "explain why the sky is blue". Then run with HAL (no
`--tts-model`) and confirm no persona line appears.
