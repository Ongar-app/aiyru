"""Распознавание речи для Aiyru (faster-whisper): текст из любого видео.

Задание JSON в stdin:
{"model": "whisper/kk-turbo", "audio": "/tmp/aiyru-x/audio.f32", "lang": "kk" или null}

audio — звук 16 кГц, моно, float32 (его готовит ffmpeg в Aiyru, поэтому
PyAV не нужен). В stdout по строке JSON на каждый кусок речи:
{"s": 1.2, "e": 3.4, "t": "текст"}, а в начале {"lang": "kk"}.
"""
import json
import os
import sys

# Длинная фраза делится на строки субтитров не длиннее стольких секунд и знаков.
MAX_SECONDS = 6.0
MAX_CHARS = 84


def lines(seg):
    """Кусок речи → строки субтитров по границам слов."""
    words = [w for w in (seg.words or []) if w.word.strip()]
    if not words or (seg.end - seg.start <= MAX_SECONDS and len(seg.text.strip()) <= MAX_CHARS):
        yield seg.start, seg.end, seg.text.strip()
        return
    cur, start = [], None
    for w in words:
        if start is None:
            start = w.start
        text = "".join(x.word for x in cur + [w]).strip()
        if cur and (w.end - start > MAX_SECONDS or len(text) > MAX_CHARS):
            yield start, cur[-1].end, "".join(x.word for x in cur).strip()
            cur, start = [], w.start
        cur.append(w)
    if cur:
        yield start, cur[-1].end, "".join(x.word for x in cur).strip()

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
        word_timestamps=True,
    )
    print(json.dumps({"lang": info.language}), flush=True)
    for seg in segments:
        for start, end, text in lines(seg):
            if text:
                print(json.dumps({"s": round(start, 2), "e": round(end, 2), "t": text}, ensure_ascii=False), flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
