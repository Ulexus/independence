# Voice and language

Independence speaks with one Piper voice and listens with one Whisper model.
Both can be swapped at launch, which is enough to practise another language
(for example Spanish) entirely offline. Downloading the files is a one-time
setup step; nothing goes online while Independence runs (a voice that would
make Piper download something while speaking is refused; see the Chinese
pinyin voices below).

## The three settings

| What | Flag (`--voice …`) | Environment variable | Default |
| --- | --- | --- | --- |
| Piper voice | `--tts-model <file.onnx>` | `INDEPENDENCE_TTS_MODEL` (and optionally `INDEPENDENCE_TTS_CONFIG`) | `local-data/piper/hal/hal.onnx` |
| Whisper model | `--whisper-model <file.bin>` | `INDEPENDENCE_WHISPER_MODEL` | `local-data/whisper/ggml-base.en.bin` |
| Whisper language | `--whisper-language <code>` | `INDEPENDENCE_WHISPER_LANGUAGE` | `en` |

- A flag wins over its environment variable.
- A voice's config is the same path plus `.json`. With `--tts-model`, that
  config is always used, so a leftover `INDEPENDENCE_TTS_CONFIG` for another
  voice cannot be paired with it.
- The language is a code such as `en` or `es` (a full name like `spanish`
  also works), or `auto` to detect the language of each recording.
  whisper.cpp decides which languages exist; an unknown one stops the launch.
- Any language other than `en` needs a **multilingual** Whisper model
  (`ggml-base.bin`). The English-only models are named `*.en.bin`; pairing one
  with another language stops the launch with a message saying so, instead of
  quietly transcribing your Spanish as English.

These settings apply to `--voice`. Typed mode and `--dictate` are unchanged.

## Spanish setup

Download once, on the machine that will run Independence:

```bash
cd ~/code/independence

# A Spanish Piper voice (Mexican Spanish, high quality).
mkdir -p local-data/piper/es_MX-claude-high
curl -fL -o local-data/piper/es_MX-claude-high/es_MX-claude-high.onnx \
  https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/es/es_MX/claude/high/es_MX-claude-high.onnx
curl -fL -o local-data/piper/es_MX-claude-high/es_MX-claude-high.onnx.json \
  https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/es/es_MX/claude/high/es_MX-claude-high.onnx.json

# The multilingual Whisper model (same size and speed class as base.en).
curl -fL -o local-data/whisper/ggml-base.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin
```

Hear the voice before using it (`--length-scale` above 1 is slower):

```bash
echo "Hola. ¿Cómo estás?" | piper -m local-data/piper/es_MX-claude-high/es_MX-claude-high.onnx -f hola.wav && aplay hola.wav
```

Other Spanish voices in the same collection: `es_ES` davefx and sharvard
(Spain, medium), `es_AR` daniela (Argentina, high), `es_MX` ald (medium).
Each voice has its own license in its model card.

### Laptop

```bash
cargo run -- --voice --language es --region MX
```

- **`--language`** is what you speak and hear: a code (`es`) or a name
  (`spanish`). Whisper listens for it, with the multilingual
  `ggml-base.bin` unless you choose a Whisper model, and the voice is an
  installed one for that language.
- **`--region`** picks the regional voice (`MX` Mexico, `ES` Spain).
- **`--voice-name`** picks one voice by name, for when language and region
  aren't enough (HAL and Patrick Stewart are both US English).

Independence finds voices by reading each `local-data/piper/*/*.onnx.json`,
so a voice you download later works too. If several match, it asks instead
of guessing: `Which voice? … Choose one with --region ES or --region MX`.
See what is installed, and the options that choose each voice:

```bash
cargo run -- --voices
```

Add `--check` to see what voice mode would use (voice, persona, Whisper
model and language) without starting it:

```bash
cargo run -- --voice --language es --region MX --check
```

Speaking English sometimes? `--language es` makes Whisper expect Spanish, and
English may be written as Spanish. For a mixed session, keep the voice and
let Whisper detect each recording:

```bash
cargo run -- --voice --language es --region MX --whisper-language auto
```

### Raspberry Pi (Hailo)

The launcher reads the same environment variables:

```bash
cd ~/code/independence
INDEPENDENCE_TTS_MODEL=$PWD/local-data/piper/es_MX-claude-high/es_MX-claude-high.onnx \
INDEPENDENCE_WHISPER_MODEL=$PWD/local-data/whisper/ggml-base.bin \
INDEPENDENCE_WHISPER_LANGUAGE=auto \
scripts/run-raspberry-pi-hailo.sh --check
```

Drop `--check` to start. `--check` runs every setup check (files, Piper,
Whisper model and language, button device, camera, bridge port), lists every
problem at once, and starts nothing.

## Chinese (Mandarin) setup

Whisper's multilingual model already understands Mandarin (`zh`); only the
voice is new. Piper has three Mandarin voices, all `zh_CN`:

| Voice | Pronunciation | Extra download |
| --- | --- | --- |
| `huayan` (medium, x_low) | espeak-ng (`cmn`) | none |
| `chaowen` (medium) | pinyin, via the g2pW model | g2pW, once |
| `xiao_ya` (medium) | pinyin, via the g2pW model | g2pW, once |

**Start with `huayan`.** It works like the HAL and Spanish voices:

```bash
cd ~/code/independence
mkdir -p local-data/piper/zh_CN-huayan-medium
curl -fL -o local-data/piper/zh_CN-huayan-medium/zh_CN-huayan-medium.onnx \
  https://huggingface.co/rhasspy/piper-voices/resolve/main/zh/zh_CN/huayan/medium/zh_CN-huayan-medium.onnx
curl -fL -o local-data/piper/zh_CN-huayan-medium/zh_CN-huayan-medium.onnx.json \
  https://huggingface.co/rhasspy/piper-voices/resolve/main/zh/zh_CN/huayan/medium/zh_CN-huayan-medium.onnx.json
# (ggml-base.bin from the Spanish setup above is also the Chinese Whisper model.)

cargo run -- --voice \
  --tts-model local-data/piper/zh_CN-huayan-medium/zh_CN-huayan-medium.onnx \
  --whisper-model local-data/whisper/ggml-base.bin \
  --whisper-language zh
```

On the Pi, use `INDEPENDENCE_TTS_MODEL`, `INDEPENDENCE_WHISPER_MODEL`, and
`INDEPENDENCE_WHISPER_LANGUAGE=zh` with `scripts/run-raspberry-pi-hailo.sh`,
as in the Spanish example.

### The pinyin voices and g2pW

`chaowen` and `xiao_ya` turn characters into pinyin with g2pW, a separate
model. **If g2pW is missing, Piper downloads it from the internet the first
time the voice speaks.** Independence does not allow that: it runs Piper in
the voice's own folder and refuses to start with a pinyin voice unless
`g2pW/g2pw.onnx` is already there. Download it once, next to the voice:

```bash
voice=local-data/piper/zh_CN-chaowen-medium
mkdir -p "$voice/g2pW"
curl -fL -o "$voice/zh_CN-chaowen-medium.onnx" \
  https://huggingface.co/rhasspy/piper-voices/resolve/main/zh/zh_CN/chaowen/medium/zh_CN-chaowen-medium.onnx
curl -fL -o "$voice/zh_CN-chaowen-medium.onnx.json" \
  https://huggingface.co/rhasspy/piper-voices/resolve/main/zh/zh_CN/chaowen/medium/zh_CN-chaowen-medium.onnx.json
curl -fL "https://huggingface.co/datasets/rhasspy/piper-checkpoints/resolve/main/zh/zh_CN/_resources/g2pw.tar.gz?download=true" |
  tar -xz -C "$voice/g2pW"
test -f "$voice/g2pW/g2pw.onnx" && echo "g2pW ready"
```

Caveats, not yet measured:

- Independence keeps one Piper running and warms a pinyin voice up with a
  Chinese word, so g2pW loads once at startup. How much slower pinyin voices
  are per sentence than `huayan` has not been measured, especially on the Pi.
- Pinyin voices need a Piper new enough to know them (the laptop's 1.8.0
  does). Check the Pi's Piper with:
  `~/.local/share/independence/piper-venv/bin/python -c "from piper.config import PhonemeType; print(PhonemeType.PINYIN)"`

### Chinese text in Independence

- Answers are split into sentences at `。`, `！`, and `？` (no space needed),
  so Chinese answers stream sentence by sentence like English ones.
- Whisper sometimes writes Traditional characters even for Mandarin speech.
  The model reads both.

## A personality for a voice

A voice can bring its own personality. Put a text file next to the voice with
the same name and `.persona.txt` instead of `.onnx`:

```text
local-data/piper/patrick-stewart/
  en_US-patrick-stewart-medium.onnx
  en_US-patrick-stewart-medium.onnx.json
  en_US-patrick-stewart-medium.persona.txt
```

When that voice is chosen (`--tts-model` or `INDEPENDENCE_TTS_MODEL`), voice
mode adds the file's text to the system message, between the teacher
guidance and the "one to three short spoken sentences" rules. The rules stay
last so a personality cannot push them aside. A voice without the file (HAL
today) is unchanged. Startup shows `Voice persona: <file name>` when one is
loaded.

- Write it as instructions to the model, for example: "Speak in the manner
  of a patient ship's captain. You are still a teacher and learning
  companion."
- It must be UTF-8 text of at most 2,048 bytes; otherwise the launch stops
  and names the file. Keep it short: the model reads it on every question,
  and on the Pi every extra sentence adds processing time.
- It is a request to the model, not enforcement. The Pi's 2B model follows
  it loosely; the laptop's 4B model follows it better.
- A Spanish voice's persona can ask the model to answer in Spanish (see the
  tutor below).
- On the Pi, copy the persona file along with the voice.
- `local-data/` is not committed, so personalities stay on your machine.

### Example: a Spanish tutor that finds your level

A voice from Spain (`es_ES-davefx-medium`, CC0) with a tutor that meets you
as if for the first time, works out your level from how you answer, and
adjusts: very short sentences with English-looking words and yes/no
questions for a beginner, more Spanish as you improve. It speaks only
Spanish, because a Spanish voice reading English sounds garbled.

```bash
voice=local-data/piper/es_ES-davefx-medium
mkdir -p "$voice"
curl -fL -o "$voice/es_ES-davefx-medium.onnx" \
  https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/es/es_ES/davefx/medium/es_ES-davefx-medium.onnx
curl -fL -o "$voice/es_ES-davefx-medium.onnx.json" \
  https://huggingface.co/rhasspy/piper-voices/resolve/v1.0.0/es/es_ES/davefx/medium/es_ES-davefx-medium.onnx.json
cat > "$voice/es_ES-davefx-medium.persona.txt" <<'PERSONA'
You are a warm, curious Spanish teacher from Spain, meeting this learner for the first time. Speak only Spanish, never English, even when the learner speaks English: your voice cannot pronounce English. You do not know their level yet, so greet them with one easy question and notice how they answer.
Match their level and keep adjusting:
- If they answer in English or seem unsure, they are a beginner: use sentences of three to six words, words that look like English ("el hotel", "la música", "es importante"), and questions they can answer with "sí", "no", or one word.
- If they answer in simple Spanish, speak simple Spanish and add one new word at a time.
- If they speak Spanish comfortably, speak at a natural pace.
When they ask what something means or say they do not understand, never translate it and never repeat the same sentence: say it again in fewer, easier Spanish words, or offer a choice between two words. Use "Se dice: ..." only to correct a mistake in their Spanish, never for English. When they ask how to say something, just give the answer. Never end two answers the same way, and never repeat a question from an earlier answer. Reuse what they already know. Keep every answer short. Use natural Spanish from Spain.
PERSONA

cargo run -- --voice --language es --region ES --whisper-language auto
```

For the Mexican voice, write the same text next to `es_MX-claude-high.onnx`
with "from Mexico" and, at the end, `Use natural Mexican Spanish ("ustedes",
everyday Mexican words).`, and start with `--region MX`.

`--whisper-language auto` lets you answer in English or Spanish, so a
beginner can say "what does that mean?" and get an easier Spanish version.
Independence keeps nothing between sessions, so each session the tutor finds
your level again.

**What to expect from the laptop's 4B model** (2026-12-06). Spanish only:
a beginner conversation ("Hola", "What does that mean?", "I don't
understand", "Sí", "Me llamo Sam"), three runs with the persona above, had
no English. An earlier version that offered English meanings was confusing
when spoken by the Spanish voice, and a version with "Start with ¿Cómo te
llamas?" and "always reply to what they said" slipped into English in two of
three runs: the built-in "answer the actual question first" pulls it toward
translating. It still answers an English question with "Se dice: ..." as if
it were a mistake and does not always react to your name. An earlier
version with the example "¿Café o té?" repeated it word for word.

The small model also copies the shape of its own recent answers, which
Independence keeps (the last six exchanges) so the conversation makes sense.
Once one answer ends with an extra question and an emoji, the following
answers tend to end the same way. In a test seeded with one such answer,
every later answer ended with the same question and 😊. With the "never end
two answers the same way" line above, the emoji went away but most answers
still ended with a similar question. Restarting Independence clears it,
because nothing is kept between sessions. From Milestone 14 the laptop
default is the larger `qwen3-vl:30b-a3b-instruct`, and voice mode tells the
model its answers are only heard; in the same test (two runs) it never
copied the emoji and its endings all differed. Its Spanish corrections have
not been tested yet. Corrections, tested with an earlier
version of the persona (three tries per sentence), are
unreliable. It missed "yo es Sam" (*yo soy*) every time, caught "no voy al
playa" (*a la playa*) two or three times out of three, and missed "me gusta
los perros" (*me gustan*). It sometimes writes wrong Spanish itself ("¿Cómo
se llama tú?" for *¿Cómo te llamas?*). `qwen3:8b` wrote more natural Spanish
but missed the same mistakes in one run. Adding a worked correction example
to the persona only fixed that exact sentence. Treat it as a speaking
partner, not a grammar authority. Whisper also tidies what you say toward
likely words, so some mistakes never reach the tutor. (`es_MX-ald-medium`,
the other Mexican voice, has a config Piper 1.8 could not read on
2026-12-03.)

## Choosing `es` or `auto`

- `es`: best for Spanish-only practice. English you speak is forced into
  Spanish words.
- `auto`: Whisper detects the language of each recording, so you can ask one
  question in English and practise the next in Spanish. A single recording
  that mixes both languages may still come out garbled.

## Headsets

A known headset plugged in at startup (so far, Apple's USB-C EarPods)
becomes the microphone and earphones. Click its middle button to start
talking, click again to send, and click while it answers to stop it.
See [headsets](headsets.md).

## What this does not do (yet)

- **The model is not told to tutor or to answer in Spanish** unless the
  voice has a persona that says so (see above). Otherwise ask it ("From now
  on, answer only in Spanish."); voice keeps the last six exchanges, so
  repeat the request after that.
- **One voice per run.** A Spanish voice reads any English answer with a
  Spanish accent; HAL reads Spanish badly.
- **Whisper corrects toward likely words.** It shows what you probably meant,
  so it cannot give pronunciation feedback.
- Multilingual `base` is slightly less accurate on English than `base.en`;
  `ggml-small.bin` is more accurate and several times slower (not measured on
  the Pi).
