# Milestone 10: Remove the Hailo system prompt cache

> Status: implemented on branch `simplify-system-prompt`, awaiting owner
> review and a Pi run.
>
> Date / owner: 2026-12-03, Sam. Follows Milestone 9 (persistent Piper and
> the timing waterfall).

## 1. Objective

Every Hailo request is read in full from an empty context. The bridge keeps
no state between requests, and Independence sends no startup "prime" request.

## 2. Why

Milestone 8 (P6) saved the Hailo context after reading the voice system
prompt and restored it before each question. The Milestone 9 waterfall showed
this made answers slower on the Pi (owner's runs, 2026-12-03):

| | Cache on | Cache off (`BRIDGE_SYSTEM_PROMPT_CACHE=0`) |
| --- | --- | --- |
| "Can you hear me?" first words | 10.9 s | 5.6 s |
| Text question first words | 10.1–12.5 s | 4.4 s |
| Photo question first words | 15.5 s | 9.7 s |
| Waterfall "processing" | 5.5–7 s | about 2–3.5 s |

With the cache on, the bridge's own `time_to_first_token_ms` was 0.63–1.47 s.
The restore ran before that timer started, so about 5 s per question was
never measured by the bridge. Two short sessions, not a controlled benchmark,
but the difference was large and consistent. The owner also asked for the
simplest design so Independence can move to other hardware.

## 3. Scope

- `tools/hailo_vlm_bridge.py`: removed the snapshot (`save_context` /
  `load_context`), `prime_system_prompt`, the system-only request path, the
  `system_prompt_cache` log field, and `--no-system-prompt-cache`. A
  system-only request is now rejected like any request whose last message is
  not a user message. Bridge version 0.5.0.
- `scripts/run-raspberry-pi-hailo.sh`: removed `BRIDGE_SYSTEM_PROMPT_CACHE`.
- `src/app.rs`, `src/think/mod.rs`: removed `prime_voice_instructions` and
  `OllamaClient::prime_instructions`.
- Tests and docs: bridge tests, launcher tests, logging, Pi guide,
  architecture, LEARNING, README, a note in Milestone 8.

## 4. Excluded

Shorter conversation history, speaking the first clause early, Whisper
settings, and model changes.

## 5. Security and privacy

Simpler than before: the Hailo now holds nothing between requests, not even
the non-private system prompt. No new data, paths, or logging. The bridge log
loses one field (`system_prompt_cache`).

## 6. Verification

Laptop, 2026-12-03: `cargo test` (256 passed, 7 ignored), `cargo clippy
--all-targets` and `cargo fmt --check` clean, `python3 -m unittest
tools/tests/test_hailo_vlm_bridge.py tools/tests/test_pi_hailo_shell_scripts.py
tools/tests/test_piper_worker.py`.

Not yet run on the Pi with this code. The cache-off timings above came from
the previous code with `BRIDGE_SYSTEM_PROMPT_CACHE=0`, which ran the same
path. **Pi run:** `scripts/run-raspberry-pi-hailo.sh`, three questions (one
with a photo); the waterfall's processing bar should be about 2–3.5 s and the
bridge log should show `context_tokens_before=0`.
