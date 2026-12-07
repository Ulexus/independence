# Milestone history

What each milestone changed, newest first, as it appeared in the README at the
time. Full specs are the `MILESTONE_*.md` files in this folder.

Milestone 14 makes the laptop use a much bigger model, Qwen3-VL 30B-A3B,
without getting slower. It holds 30 billion weights but uses only about 3
billion for each word, and on this laptop the speed of writing depends on
how much it reads from memory per word, so it writes about 33 tokens (pieces of words) a
second against the old 4B model's 28. It needs a 19 GB download and about 22 GB of
memory. Voice mode also now tells the model that you only hear its answers,
so it should write plain spoken sentences: no emoji, asterisks or numbered
lists, which the voice would otherwise read out loud. That is a request to
the model, not a filter; in tests the 30B model followed it every time, and
the old 4B did not always. See [the milestone](MILESTONE_14_LAPTOP_MODEL_AND_SPOKEN_ANSWERS.md).

Milestone 13 lets you choose voice mode by language and region instead of
file paths. `--language es --region MX` practises Mexican Spanish: Whisper
expects Spanish (with its multilingual model) and the Mexican voice, with its
tutor persona, speaks. Independence finds voices by the language written in
their own settings files, so a newly downloaded voice works too. When several
match, it asks ("Which voice? … --region ES or --region MX") instead of
guessing, the same answer a future spoken "Spain or Mexico?" will use.
`--voices` lists what is installed, and `--check` shows what voice mode
would use without starting it.
See [the milestone](MILESTONE_13_LANGUAGE_AND_REGION.md) and
[voice and language](../voice-and-language.md#laptop).

Milestone 12 adds headset profiles. Plug Apple's USB-C EarPods in before
starting voice mode and Independence uses their microphone and earphones with
no flags. Click the middle button to start talking, click again to send, and
click while it answers to stop it, with a short sound to say it cancelled
(holding it doesn't work: these EarPods mute their microphone while a button
is held). The cancel sound plays for ESC on the keyboard too. + and − change the earphones' volume
(put back where it was on exit). The keyboard still works
for photos and cancelling. Reading the buttons needs a one-time permission
rule that covers only these EarPods. `--headset off` skips it. See
[the milestone](MILESTONE_12_HEADSET_PROFILE.md) and [headsets](../headsets.md).

Milestone 11 lets a voice bring a personality. Put a short text file next to
a Piper voice, with `.persona.txt` in place of `.onnx`, and choosing that
voice also adds the text to the model's instructions, between the teacher
guidance and the "short spoken sentences" rules. Independence stays a teacher
and learning companion; the persona changes how it talks. Startup shows
`Voice persona: <file name>`, the text is never logged, and a file over
2 KB or not UTF-8 stops the launch. Voices without one, like HAL, are
unchanged. See [the milestone](MILESTONE_11_VOICE_PERSONA.md)
and [how to write one](../voice-and-language.md#a-personality-for-a-voice).

Milestone 10 removes the Hailo system prompt cache. The Pi bridge used to
save the Hailo's context after reading the system prompt and restore it
before every question. The waterfall showed that restore cost about 5 s per
question, more than simply re-reading the prompt; turning it off brought
first words from 10–15 s down to 4.5–10 s. Now every question is read in
full from an empty context, and the bridge keeps nothing between requests,
which is also simpler to move to other hardware. See
[the milestone](MILESTONE_10_NO_HAILO_PROMPT_CACHE.md) and
[why it was removed](../../LEARNING.md#why-the-hailo-system-prompt-cache-was-removed-milestone-10).

Milestone 9 keeps Piper running. Starting Piper and loading the voice took
1.1–2.3 s per sentence on the laptop (about 3–4 s on the Pi), while a loaded
voice speaks a sentence in about 0.03 s. Now one Piper worker loads the voice
when voice mode starts, and "Voice mode is ready" appears only after it has.
Each sentence is sent to that worker; audio never touches disk. Escape and a
new press still stop speech immediately. Piper is treated as part of the
program: if it fails to load, crashes, or hangs on a sentence, Independence
stops with an error. See [the milestone](MILESTONE_9_PERSISTENT_PIPER.md)
and [why Piper stays running](../../LEARNING.md#why-piper-stays-running-milestone-9).

Every voice request now ends with a timing waterfall, one row per model,
measured from the moment ENTER is released (an example from the tests, with a
cold start):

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

`whisper` is transcription, `model` is the language model (░ loading, █
processing your question, and the photo when there is one, ▒ writing, ◆ a
sentence ready), `piper` is turning each sentence into audio, and `speaker` is
playback (│ between sentences, ··· where speech waited). "First words" counts
from releasing ENTER to the first audio. Each part has its own
colour in a terminal (`cargo test --lib waterfall::tests::preview -- --ignored
--nocapture` shows samples). It is never spoken and contains timings only.
See [logging](../logging.md#timing-waterfall).

Whisper now runs once, after you release ENTER, on every device. The laptop
used to re-transcribe the recording every 750 ms while ENTER was held, for a
live transcript that was no longer shown anywhere; that work competed with
the real transcription and has been removed.

On the laptop, voice mode now loads the Ollama model at startup (and reads
the system prompt once), keeps it loaded while Independence runs instead of
letting Ollama drop it after 5 idle minutes, and unloads it when voice mode
ends. Your first question is no longer the slow one; if the model cannot be
loaded, voice mode does not start.

Since Milestone 8 (not a milestone of its own): the Piper voice, the Whisper
model, and the language Whisper listens for can be chosen at launch
(`--tts-model`, `--whisper-model`, `--whisper-language`, or matching
environment variables), which is enough to practise Spanish or Mandarin offline. Chinese answers stream
sentence by sentence (`。`, `！`, `？`), and a Piper voice that would download a
pronunciation model while speaking is refused at launch. A
non-English language with an English-only Whisper model stops the launch
instead of mishearing. On the Pi, `scripts/run-raspberry-pi-hailo.sh --check`
checks the whole setup at once. See [voice and language](../voice-and-language.md).

Milestone 8 attacks latency on the Hailo Pi. The model was already running at
Hailo's advertised ~4.9 tokens/s; the wait came from what we asked of it. Voice
answers now stream: each sentence is printed and spoken as soon as the model
finishes it, with the next sentence synthesized while the current one plays.
Escape or a new question stops the Hailo immediately instead of letting it
finish an abandoned answer. Voice asks for one to three short sentences, a
photo is sent only with the question that took it, and the system prompt is
loaded into the bridge once at startup instead of every turn. (A shorter
Whisper window was tried and turned off: it made transcripts repeat.) Voice
keeps the last six exchanges instead of needing `/reset`, and Whisper's
"[BLANK_AUDIO]"-style markers are never sent as questions. The bridge log now shows
prompt tokens, time to first token, output tokens, and tokens/s for every
question. See [the milestone](MILESTONE_8_PI_VOICE_LATENCY.md)
and [the learning notes](../../LEARNING.md#latest-milestone-where-the-pi-voice-latency-went-milestone-8).

Milestone 7 made the Pi voice loop reliable and starts it immediately.
Ephemeral Mode begins at launch (no five-second hold, no `--mode` option), and
pressing ENTER opens the microphone at once: status lines such as
"Listening...", "Transcribing...", and "Asking the local model..." are shown
on screen only, never spoken. The microphone callback now hands audio
to the recording thread through a lock-free ring buffer, and the Hailo Pi
profile no longer re-transcribes while you hold ENTER, so releasing during a
photo capture no longer loses the recording; the turn waits for the photo and
sends both. Presses under 300 ms say "Recording too short", and each status
line appears once, in order, with "Ready" after the answer. On the Pi,
`scripts/run-raspberry-pi-hailo.sh` now checks the setup, starts the Hailo
bridge, and runs Independence in one command; a missing camera is a fatal
startup error for this profile. See
[the milestone](MILESTONE_7_PI_VOICE_RELIABILITY.md) and
[the learning notes](../../LEARNING.md#latest-milestone-pi-voice-reliability-and-immediate-start-milestone-7).

