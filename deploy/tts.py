"""Озвучка для Aiyru (Piper): читает задание JSON из stdin и пишет по WAV на фразу.

{"model": "voices/kk_KZ-issai-high.onnx", "speaker": 3,
 "items": [{"text": "Сәлем", "file": "/tmp/aiyru-x/tts/00000.wav", "length_scale": 1.0}, ...]}

Модель загружается один раз, поэтому сотни коротких фраз идут быстро.
length_scale меньше 1 — речь быстрее (чтобы фраза уложилась в своё время).
"""
import json
import sys
import wave

from piper import PiperVoice, SynthesisConfig


def main() -> int:
    job = json.load(sys.stdin)
    voice = PiperVoice.load(job["model"])
    speaker = job.get("speaker")
    for i, item in enumerate(job["items"]):
        cfg = SynthesisConfig(speaker_id=speaker, length_scale=item.get("length_scale") or 1.0)
        with wave.open(item["file"], "wb") as w:
            voice.synthesize_wav(item["text"], w, syn_config=cfg)
        print(i + 1, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
