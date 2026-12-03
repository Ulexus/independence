"""Tests for the persistent Piper worker's protocol, with a fake voice."""

from __future__ import annotations

import io
import json
import sys
import unittest
import wave
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

import piper_worker  # noqa: E402


class FakeChunk:
    def __init__(self, audio: bytes) -> None:
        self.audio_int16_bytes = audio


class FakeConfig:
    sample_rate = 22050


class FakeVoice:
    config = FakeConfig()

    def __init__(self, fail_on: str | None = None) -> None:
        self.fail_on = fail_on
        self.spoken: list[str] = []

    def synthesize(self, text: str):
        if text == self.fail_on:
            raise ValueError(f"cannot say {text}")
        self.spoken.append(text)
        # Two "sentence" chunks, like Piper.
        return [FakeChunk(b"\x01\x00" * 10), FakeChunk(b"\x02\x00" * 5)]


def requests(*lines: object) -> io.BytesIO:
    return io.BytesIO(
        b"".join(
            (line if isinstance(line, bytes) else json.dumps(line).encode()) + b"\n"
            for line in lines
        )
    )


def replies(out: io.BytesIO) -> list[tuple[dict, bytes]]:
    data = io.BytesIO(out.getvalue())
    result = []
    while line := data.readline():
        header = json.loads(line)
        result.append((header, data.read(header.get("bytes", 0))))
    return result


class PiperWorkerTest(unittest.TestCase):
    def test_loads_once_warms_up_then_answers_each_sentence_in_order(self) -> None:
        voice = FakeVoice()
        loads = []
        out = io.BytesIO()
        status = piper_worker.serve(
            requests({"id": 1, "text": "One."}, {"id": 2, "text": "Two."}),
            out,
            lambda: loads.append(1) or voice,
        )
        self.assertEqual(status, 0, "stdin closing ends the worker cleanly")
        self.assertEqual(loads, [1])
        self.assertEqual(voice.spoken, [piper_worker.WARM_UP_TEXT, "One.", "Two."])

        (ready, _), (first, audio), (second, _) = replies(out)
        self.assertTrue(ready["ready"])
        self.assertIn("load_ms", ready)
        self.assertEqual((first["id"], second["id"]), (1, 2))
        with wave.open(io.BytesIO(audio)) as wav:
            self.assertEqual(wav.getframerate(), 22050)
            self.assertEqual(wav.getnchannels(), 1)
            self.assertEqual(wav.getsampwidth(), 2)
            self.assertEqual(wav.getnframes(), 15)

    def test_pinyin_voices_warm_up_in_chinese(self) -> None:
        class PinyinConfig(FakeConfig):
            phoneme_type = "pinyin"

        voice = FakeVoice()
        voice.config = PinyinConfig()
        piper_worker.serve(requests(), io.BytesIO(), lambda: voice)
        self.assertEqual(voice.spoken, [piper_worker.WARM_UP_TEXT_PINYIN])

    def test_text_with_no_sound_is_a_valid_empty_wav(self) -> None:
        class Silent(FakeVoice):
            def synthesize(self, text: str):
                return []

        out = io.BytesIO()
        piper_worker.serve(requests({"id": 1, "text": "..."}), out, Silent)
        _, (header, audio) = replies(out)
        with wave.open(io.BytesIO(audio)) as wav:
            self.assertEqual(wav.getnframes(), 0)
        self.assertEqual(header["bytes"], len(audio))

    def test_a_voice_that_fails_to_load_reports_why_and_exits(self) -> None:
        def broken():
            raise FileNotFoundError("voice.onnx")

        out = io.BytesIO()
        status = piper_worker.serve(requests({"id": 1, "text": "x"}), out, broken)
        self.assertEqual(status, 1)
        [(header, _)] = replies(out)
        self.assertEqual(header, {"error": "FileNotFoundError: voice.onnx"})

    def test_a_failed_sentence_reports_only_the_exception_class(self) -> None:
        out = io.BytesIO()
        piper_worker.serve(
            requests({"id": 4, "text": "a private sentence"}),
            out,
            lambda: FakeVoice(fail_on="a private sentence"),
        )
        _, (header, _) = replies(out)
        self.assertEqual(header, {"id": 4, "error": "ValueError"})
        self.assertNotIn(b"private", out.getvalue())

    def test_a_malformed_request_stops_the_worker(self) -> None:
        out = io.BytesIO()
        status = piper_worker.serve(requests(b"not json"), out, FakeVoice)
        self.assertEqual(status, 2)
        self.assertEqual(replies(out)[-1][0], {"id": None, "error": "MalformedRequest"})


if __name__ == "__main__":
    unittest.main()
