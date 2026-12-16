"""Распознавание речи для Aiyru (faster-whisper): текст из любого видео.

Задание JSON в stdin:
{"model": "whisper/small", "audio": "/tmp/aiyru-x/audio.f32", "lang": "kk" или null}

audio — звук 16 кГц, моно, float32 (его готовит ffmpeg в Aiyru, поэтому
PyAV не нужен). В stdout по строке JSON на каждый кусок речи:
{"s": 1.2, "e": 3.4, "t": "текст"}, а в начале {"lang": "kk"}.
"""
import json
import os
import sys

import numpy as np
from faster_whisper import WhisperModel


def main() -> int:
    job = json.load(sys.stdin)
    audio = np.fromfile(job["audio"], dtype=np.float32)
    threads = int(os.environ.get("WHISPER_THREADS") or os.cpu_count() or 4)
    model = WhisperModel(job["model"], device="cpu", compute_type="int8", cpu_threads=threads)
    segments, info = model.transcribe(
        audio,
        language=job.get("lang") or None,
        beam_size=1,
        vad_filter=True,
        condition_on_previous_text=False,
    )
    print(json.dumps({"lang": info.language}), flush=True)
    for s in segments:
        text = s.text.strip()
        if text:
            print(json.dumps({"s": round(s.start, 2), "e": round(s.end, 2), "t": text}, ensure_ascii=False), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
