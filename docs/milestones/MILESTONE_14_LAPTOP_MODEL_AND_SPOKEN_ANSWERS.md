# Milestone 14: a bigger laptop model, and answers written to be heard

> Status: awaiting owner approval (manual steps pending)
>
> Date / owner: 2026-12-07, Sam. Decisions approved in conversation:
>
> - make `qwen3-vl:30b-a3b-instruct` the laptop default ("yeah make it the
>   laptop default");
> - tell the model that its answers are only heard, so it stays away from
>   symbols, rather than changing its text after it is written (an earlier
>   proposal to strip emoji before Piper was declined in favour of guiding
>   the model).

## 1. Objective

On the laptop, voice and typed mode use Qwen3-VL 30B-A3B by default. In voice
mode the model is told that everything it writes is spoken and never seen,
so it writes plain spoken sentences: no emoji, asterisks, markdown, lists or
numbered steps.

## 2. Why the capability is needed

Piper reads every character. Measured on 2026-12-06, "¡Dime! 🌞" took 1.7 s
to say against 0.6 s for "¡Dime!", and "\*\*Dime\*\*" took 2.8 s, so emoji
and asterisks are spoken as noise. The 4B model sometimes added an emoji,
then copied it into every later answer from the conversation history. The
voice rules already said "no … emoji"; the 4B did not reliably follow them.

The 30B-A3B is a "mixture of experts": 30.5B weights, of which about 3.3B
(8 of 128 experts) are used per token. Writing a token is limited by how fast
memory delivers weights (about 89.6 GB/s on this laptop), and it reads about
2 GB per token instead of the 4B's ~2.7 GB. So it is larger and smarter but
not slower.

## 3. Scope

- `src/profile.rs`: `LAPTOP_MODEL` becomes `qwen3-vl:30b-a3b-instruct`.
- `src/think/mod.rs`: `DEFAULT_OLLAMA_MODEL` (typed mode) becomes the same.
- `src/think/voice.txt`: the voice rules say the answer is heard and never
  seen, name what to avoid, and say steps as "first, then, and finally".
- Unchanged: the Pi profiles (`gemma3:1b`, Hailo `qwen3-vl:2b-instruct`),
  `--model`, `INDEPENDENCE_MODEL`/`OLLAMA_MODEL`, the persona position, the
  token cap, and the typed-mode teacher prompt (typed answers may still use
  markdown, which is fine on screen).

## 4. Explicitly excluded work

- Removing symbols from the model's text in code (declined, see above).
- Per-model instruction files. Both laptop models did best with the same
  wording, so one shared file is enough for now.
- Changing the context size, quantization or Ollama settings.

## 5. Expected behavior

- `cargo run -- --voice` loads the 30B-A3B at startup (about 15–20 s the
  first time, as Independence already warms the model before listening) and
  answers in plain spoken sentences.
- If the model is not downloaded, startup fails at the model warm-up as it
  would for any missing model; `ollama pull qwen3-vl:30b-a3b-instruct` fixes
  it, or `--model qwen3-vl:4b-instruct` uses the smaller one.
- The rules are a **request to the model, not enforcement**. Nothing removes
  a symbol the model writes anyway; it would be spoken.

## 6. Implementation boundaries

Two constants and one text file. The system message is still built by
`voice_instructions` (teacher, then persona, then voice rules last).

## 7. Security and privacy threat review

- **Network:** none added. The model is downloaded once with `ollama pull`
  by the owner; at runtime Independence still talks only to Ollama on
  127.0.0.1.
- **Memory:** the model uses about 22 GB of GPU-shared memory with a 32K
  context (measured with `ollama ps`), under this laptop's ~30 GB limit. A
  machine with less will fall back to running partly on the CPU in Ollama,
  slower but still local.
- **Data:** no new data is stored, logged or sent. The voice rules contain no
  private information.
- Review complete for this scope; no unresolved owner approvals.
  [Checklist](../security/REVIEW_CHECKLIST.md).

## 8. Automated tests

- `profile.rs`: `the_laptop_default_is_the_mixture_of_experts_vision_model`.
- `think/mod.rs`: `voice_instructions_say_the_answer_is_only_heard` (the
  wording names what is ruled out and asks for steps as sentences). The
  existing tests still check that the voice rules come last.

## 9. Manual verification procedure

1. `ollama pull qwen3-vl:30b-a3b-instruct` (once, 19 GB).
2. `cargo run -- --voice --check`: shows `Model: qwen3-vl:30b-a3b-instruct`.
3. `cargo run -- --voice`, ask "What are the steps to change a flat tire?":
   a spoken answer with no "one, two, three" list.
4. `cargo run -- --voice --language es --region MX --whisper-language auto`:
   a few turns of the tutor; no emoji are spoken and the endings vary.
5. `ollama ps` while it runs: `100% GPU`.

## 10. Acceptance criteria

- The laptop default is the 30B-A3B; the Pi defaults are unchanged.
- In the model tests below, voice answers contain no emoji or markdown.
- No new network access or stored data.

## 11. Documentation updates

`README.md` (quick start), `docs/ARCHITECTURE.md`, `docs/voice-and-language.md`,
`LEARNING.md`, `docs/milestones/README.md`.

## 12. Completion report

**Files changed:** `src/profile.rs`, `src/think/mod.rs`,
`src/think/voice.txt`, the docs above, and this spec.

**Model tests (2026-12-07, Framework Laptop 16, Ollama 0.40.14,** the same
system message Independence builds, sent directly to Ollama; not through
the microphone and speaker):

| Test | 4B, old rules | 30B, old rules | 4B, new rules | 30B, new rules |
| --- | --- | --- | --- | --- |
| 12 English questions that invite lists | clean | 2 with lists | clean | clean, twice |
| 6 tutor turns after an answer ending in 🌞 | 🌞 in all 6 | clean | clean once, 🌞 in all 6 once | clean, twice |

Speed with short answers: 4B about 28 tokens/s, 30B-A3B about 33 tokens/s
(three questions each, after loading).

**Run:** `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
`cargo test`: pass (305 library tests). `--voice --check` shows the new
model. One typed question answered with it.

**Not tested:** voice mode through the microphone and EarPods (manual steps
3–5), the Pi profiles (they share `voice.txt`; the longer rules add about 66
tokens to the system message, measured with the 4B's tokenizer: 44 → 110
for a message with only the rules; untested on the Pi), and the 30B's Spanish
corrections.

**Experiment:** run `ollama ps` and then `cat
/sys/class/drm/card1/device/mem_info_gtt_used` while the 30B is loaded, and
compare with the 4B: the difference is the model plus its conversation
memory.
