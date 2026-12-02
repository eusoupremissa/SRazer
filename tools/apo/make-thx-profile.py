#!/usr/bin/env python3
"""Validate and wrap the locally rendered OEM responses in a 16-channel float WAV."""
import argparse
import array
import math
from pathlib import Path
import struct
import sys
import uuid

CHANNELS = 8
EARS = 2
MIN_FRAMES = 32 * 512
MAX_FRAMES = 64 * 512
LEVEL = 0.25

def read_rendered(path):
    limit = (CHANNELS + 1) * MAX_FRAMES * EARS * 4
    with path.open("rb") as source:
        raw = source.read(limit + 1)
    stride = (CHANNELS + 1) * EARS * 4
    if len(raw) not in (stride * MIN_FRAMES, stride * MAX_FRAMES):
        raise ValueError("Unexpected OEM response length.")
    samples = array.array("f")
    samples.frombytes(raw)
    if sys.byteorder != "little":
        samples.byteswap()
    if not all(math.isfinite(value) for value in samples):
        raise ValueError("O motor produziu amostras não finitas.")
    return samples

def validate(samples):
    stride = len(samples) // (CHANNELS + 1)
    if any(max(map(abs, samples[(c + 1) * stride - 512 * EARS:(c + 1) * stride])) > 1e-7
           for c in range(CHANNELS)):
        raise ValueError("The engine response remains above the noise threshold at the end of the render.")
    taps = next((taps for taps in (4096, 8192, 16384, 32768)
        if all(max(map(abs, samples[c * stride + taps * EARS:(c + 1) * stride]), default=0.) <= 1e-7
               for c in range(CHANNELS))), None)
    if taps is None:
        raise ValueError("The OEM tail exceeds the supported profile length.")
    for channel in range(CHANNELS):
        response = samples[channel * stride:(channel + 1) * stride]
        if any(max(abs(value) for value in response[ear:taps * EARS:EARS]) < 1e-4 for ear in range(EARS)):
            raise ValueError(f"Channel {channel} did not produce a signal in both ears.")
    error = reference = 0.0
    delay = 17 * EARS
    for index, measured in enumerate(samples[CHANNELS * stride:]):
        estimate = 0.5 * samples[index]
        if index >= delay:
            estimate -= 0.5 * samples[5 * stride + index - delay]
        error += (estimate - measured) ** 2
        reference += measured ** 2
    if not reference or math.sqrt(error / reference) > 1e-5:
        raise ValueError("A convolução não reproduziu a mistura de referência do motor.")
    return taps, math.sqrt(error / reference)

def wave_file(samples, taps):
    count = CHANNELS * EARS
    stride = len(samples) // (CHANNELS + 1)
    data = array.array("f", (
        samples[channel * stride + frame * EARS + ear] / LEVEL
        for frame in range(taps) for channel in range(CHANNELS) for ear in range(EARS)
    ))
    if sys.byteorder != "little":
        data.byteswap()
    subtype = uuid.UUID("00000003-0000-0010-8000-00aa00389b71").bytes_le
    sample_rate = 48000
    fmt = struct.pack("<HHIIHHHHI", 0xfffe, count, sample_rate,
                      sample_rate * count * 4, count * 4, 32, 22, 32, 0) + subtype
    body = b"WAVEfmt " + struct.pack("<I", len(fmt)) + fmt
    body += b"data" + struct.pack("<I", len(data) * 4) + data.tobytes()
    return b"RIFF" + struct.pack("<I", len(body)) + body

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    samples = read_rendered(args.raw)
    taps, error = validate(samples)
    with args.output.open("xb") as target:
        target.write(wave_file(samples, taps))
    print(f"8 canais, 2 ouvidos, {taps} quadros, erro relativo {error:.3g}")

if __name__ == "__main__":
    main()
