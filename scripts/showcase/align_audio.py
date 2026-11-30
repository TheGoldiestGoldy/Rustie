#!/usr/bin/env python3
"""Find how far a clean audio take lags the audio recorded with the video.

The video pass runs PulseAudio with Rusty's short fixed period, so its sound
is in sync with the picture but can drop out on a loaded headless machine.
The clean pass uses Pulse's default buffer (RUSTIE_PULSE_DEFAULT_BUFFER=1),
which never drops out but is late by an unknown amount. Both play the same
notes, so cross-correlating their envelopes gives the shift to apply.

Usage: align_audio.py VIDEO_AUDIO.f32 CLEAN_AUDIO.f32  -> prints seconds
(mono float32 little-endian at 44.1 kHz). Positive: trim that much from the
start of the clean take.
"""
import sys
import numpy as np

SR = 44100
HOP = 64


def envelope(path):
    x = np.fromfile(path, dtype=np.float32)
    n = len(x) // HOP
    e = np.abs(x[: n * HOP]).reshape(n, HOP).max(axis=1)
    return e - e.mean()


a = envelope(sys.argv[1])
b = envelope(sys.argv[2])
size = 1 << int(np.ceil(np.log2(len(a) + len(b))))
corr = np.fft.irfft(np.fft.rfft(b, size) * np.conj(np.fft.rfft(a, size)), size)
lag = int(np.argmax(corr))
if lag > size // 2:
    lag -= size
print(f"{lag * HOP / SR:.4f}")
