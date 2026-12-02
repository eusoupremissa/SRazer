#!/usr/bin/env python3
"""Extract the spatial parameters of a Kraken Ultimate Headphones5 preset."""
import argparse
import json
from pathlib import Path

ORDER = ("L", "R", "C", "Lfe1", "Ls", "Rs", "Lss", "Rss")

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("preset", type=Path)
    parser.add_argument("parameters", type=Path)
    args = parser.parse_args()
    with args.preset.open() as source:
        preset = json.load(source)
    if (preset.get("hardwareId") != r"usb\1532\0527"
            or preset.get("outputDevice") != "Headphones"
            or preset.get("spatialEnabled") is not True
            or preset.get("spatialProcessingMode") != "Headphones5"):
        parser.error("expected an enabled Kraken Ultimate Headphones5 preset")
    room, emitters = preset["room"], preset["emitterPositions"]
    groups = [room["roomDimensions"], room["roomReflectivity"], *(emitters[key] for key in ORDER)]
    if [len(group) for group in groups] != [3, 6] + [3] * len(ORDER):
        parser.error("unexpected room or emitter dimensions")
    name = room["roomName"]
    if not (name.isascii() and name.isalpha() and len(name) <= 7):
        parser.error("unsupported room name")
    with args.parameters.open("x") as target:
        target.write(name + "\n")
        for group in groups:
            target.write(" ".join(format(float(value), ".9g") for value in group) + "\n")

if __name__ == "__main__":
    main()
