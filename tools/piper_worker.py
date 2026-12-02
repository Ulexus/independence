"""Independence's persistent Piper worker.

Piper owns phonemization and ONNX inference. This worker only loads one voice
once, then turns one sentence at a time into WAV bytes, so each sentence no
longer pays for starting Piper and loading the voice.

Independence starts it (embedded in the binary, run with `python -P -c`) at
voice startup and talks to it over stdin/stdout only: no network port and no
files. Protocol, one JSON object per line:

  worker → {"ready": true, "load_ms": 912}            once, after loading
           {"error": "VoiceLoadFailed: <reason>"}      instead, if loading fails
  request ← {"id": 7, "text": "One sentence."}
  reply   → {"id": 7, "bytes": 123456}  followed by exactly that many WAV bytes
           {"id": 7, "error": "<ExceptionClass>"}     if synthesis fails

The worker exits when stdin closes (Independence quit or crashed). It ignores
Ctrl-C so the terminal's interrupt reaches Independence, which decides. It
never logs or echoes the text it was given.
"""

from __future__ import annotations

import argparse
import io
import json
import signal
import sys
import time
import wave
from pathlib import Path
from typing import BinaryIO, Callable, Iterable, Protocol

WARM_UP_TEXT = "Ready."
# Mandarin pinyin voices load g2pW on first use; warming up with Chinese
# loads it now, at startup, instead of on the first answer.
WARM_UP_TEXT_PINYIN = "你好。"


class Chunk(Protocol):
    audio_int16_bytes: bytes


class Voice(Protocol):
    @property
    def config(self): ...

    def synthesize(self, text: str) -> Iterable[Chunk]: ...


def load_piper_voice(model: Path, config: Path) -> Voice:
    from piper import PiperVoice

    # Resources Piper fetches on demand (g2pW for pinyin voices) are looked for
    # next to the voice. Independence refuses a pinyin voice unless g2pW is
    # already there, so this never becomes a download.
    return PiperVoice.load(model, config_path=config, download_dir=model.parent)


def warm_up_text(voice: Voice) -> str:
    phoneme_type = getattr(voice.config, "phoneme_type", None)
    if getattr(phoneme_type, "value", phoneme_type) == "pinyin":
        return WARM_UP_TEXT_PINYIN
    return WARM_UP_TEXT


def to_wav(voice: Voice, text: str) -> bytes:
    audio = b"".join(chunk.audio_int16_bytes for chunk in voice.synthesize(text))
    buffer = io.BytesIO()
    with wave.open(buffer, "wb") as wav:
        wav.setnchannels(1)
        wav.setsampwidth(2)
        wav.setframerate(voice.config.sample_rate)
        wav.writeframes(audio)
    return buffer.getvalue()


def send(out: BinaryIO, message: dict, payload: bytes = b"") -> None:
    out.write(json.dumps(message).encode("utf-8") + b"\n")
    out.write(payload)
    out.flush()


def serve(
    requests: BinaryIO,
    out: BinaryIO,
    load: Callable[[], Voice],
) -> int:
    started = time.monotonic()
    try:
        voice = load()
        to_wav(voice, warm_up_text(voice))
    except Exception as error:  # noqa: BLE001 - reported to Independence, then exit
        # Loading happens before any user text exists, so the reason is safe
        # to show and is what someone needs to fix their setup.
        send(out, {"error": f"{type(error).__name__}: {error}"})
        return 1
    send(out, {"ready": True, "load_ms": round((time.monotonic() - started) * 1000)})

    for line in requests:
        try:
            request = json.loads(line)
            request_id = int(request["id"])
            text = str(request["text"])
        except (ValueError, KeyError, TypeError):
            send(out, {"id": None, "error": "MalformedRequest"})
            return 2
        try:
            audio = to_wav(voice, text)
        except Exception as error:  # noqa: BLE001
            # Only the exception class: its message could contain the text.
            send(out, {"id": request_id, "error": type(error).__name__})
            continue
        send(out, {"id": request_id, "bytes": len(audio)}, audio)
    return 0


def main(argv: list[str]) -> int:
    signal.signal(signal.SIGINT, signal.SIG_IGN)
    parser = argparse.ArgumentParser(prog="piper_worker")
    parser.add_argument("--model", required=True, type=Path)
    parser.add_argument("--config", required=True, type=Path)
    arguments = parser.parse_args(argv)
    try:
        return serve(
            sys.stdin.buffer,
            sys.stdout.buffer,
            lambda: load_piper_voice(arguments.model, arguments.config),
        )
    except BrokenPipeError:
        # Independence went away while a reply was being written.
        return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
