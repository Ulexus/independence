# Independence

Independence is a voice assistant that runs entirely on your own device. Hold
a button, ask a question out loud, or show it something with the camera, and
it answers out loud. It never needs an account, a subscription, or the
internet. Its goal is to help you understand the physical world and become more
capable, with your head up rather than down at another screen.

> **Status:** experimental prototype. It works on a Linux laptop and on a
> Raspberry Pi 5 with a Hailo-10H accelerator. It is not yet a product.

## How it works

```
hold to talk ─► Whisper ─────────► Qwen3-VL ─────────────► Piper ──────────► speaker
                speech to text     answers, sees photos    text to speech
```

- **Local only.** Speech, photos, and answers stay on the device. Nothing is
  sent to a cloud service or downloaded while it runs. (Timing telemetry can
  be exported, but only if you configure it, and it never contains what you
  said.)
- **Temporary by default.** Conversations live in memory and are discarded
  when the program exits.
- **The camera only on request.** A photo is taken only when you ask for one.

## A free language tutor on your own computer

Independence can be a patient speaking partner for learning a language, with
a [tutor](docs/voice-and-language.md#example-a-spanish-tutor-that-finds-your-level)
that works out your level as you talk; so far only Spanish, with a voice from
Mexico or Spain, has been tested. It's free, needs no account or internet
once set up, and nothing you say leaves your computer. Treat it as a
conversation partner rather than a grammar authority, since its corrections
are still being tested.

```bash
cargo run -- --voice --language es --region MX
```

Written in Rust. More in [the vision](VISION.md) and
[the architecture](docs/ARCHITECTURE.md).

## Quick start (Linux laptop)

You need Rust, [Ollama](https://ollama.com), and the build tools for
whisper.cpp (`cmake`, `clang`, `libasound2-dev` on Debian/Ubuntu).

```bash
# 1. The model (once, 19 GB; needs about 22 GB of memory the GPU can use)
ollama pull qwen3-vl:30b-a3b-instruct
# On a machine with less memory, use the 3.3 GB model instead and add
# --model qwen3-vl:4b-instruct to the commands below.

# 2. Speech: Piper, a voice, and Whisper (once)
python3 -m venv ~/.local/share/independence/piper-venv
~/.local/share/independence/piper-venv/bin/pip install 'piper-tts==1.8.0'
mkdir -p local-data/piper/hal local-data/whisper
curl -fL -o local-data/piper/hal/hal.onnx \
  https://huggingface.co/campwill/HAL-9000-Piper-TTS/resolve/main/hal.onnx
curl -fL -o local-data/piper/hal/hal.onnx.json \
  https://huggingface.co/campwill/HAL-9000-Piper-TTS/resolve/main/hal.onnx.json
curl -fL -o local-data/whisper/ggml-base.en.bin \
  https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin

# 3. Run: type questions, or hold ENTER to talk
cargo run
INDEPENDENCE_PIPER_COMMAND=~/.local/share/independence/piper-venv/bin/piper \
  cargo run -- --voice --input terminal
```

## Everyday commands

| I want to… | Command |
| --- | --- |
| Talk to Independence | `cargo run -- --voice` |
| Type instead | `cargo run` |
| Practise Spanish (Mexico) | `cargo run -- --voice --language es --region MX --whisper-language auto` |
| Practise Spanish (Spain) | `cargo run -- --voice --language es --region ES --whisper-language auto` |
| See which voices I have | `cargo run -- --voices` |
| See what it would use, without starting | add `--check`, e.g. `cargo run -- --voice --language es --region MX --check` |
| Ignore a plugged-in headset | add `--headset off` |

The Spanish tutor works out your level from how you answer: say "Hola" to
start, and "no entiendo" or "what does that mean?" when you're lost.
`--whisper-language auto` lets you answer in English or Spanish. The tutor is
a personality file next to the voice
([how to write one](docs/voice-and-language.md#example-a-spanish-tutor-that-finds-your-level)).

**While it runs:**

- **Keyboard:** hold ENTER and talk, release to send; P takes a photo, ESC
  cancels.
- **USB-C EarPods:** click the middle button to talk, click again to send,
  click during an answer to stop it; + and − change the volume.
- **Quit:** Ctrl+C.

If Piper is in its own virtual environment (step 2 above), put
`INDEPENDENCE_PIPER_COMMAND=~/.local/share/independence/piper-venv/bin/piper`
in front of each voice command.

Other voices, other languages, and voice personalities:
[voice and language](docs/voice-and-language.md). With USB-C EarPods plugged
in, voice mode uses their microphone and buttons: [headsets](docs/headsets.md).

## Raspberry Pi

1. [Base Pi setup](docs/raspberry-pi.md)
2. [Build Independence and check the hardware](docs/raspberry-pi-independence.md)
3. [Install the Hailo-10H and Qwen3-VL](docs/raspberry-pi-hailo-qwen3.md)
4. Run `scripts/run-raspberry-pi-hailo.sh` (add `--check` to test the setup first)

## Documentation

- [Project purpose and boundaries](docs/PROJECT.md) · [Roadmap](docs/ROADMAP.md)
- [Architecture](docs/ARCHITECTURE.md) · [Learning guide](LEARNING.md)
- [Security and privacy threat model](docs/security/THREAT_MODEL.md)
- [Logging and timing](docs/logging.md)
- [Development rules](AGENTS.md) · [Milestone history](docs/milestones/README.md)

## Development

```bash
cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test
```
