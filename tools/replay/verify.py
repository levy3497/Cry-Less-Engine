"""Check the bundled It Was Right There replay without changing the emitter."""

import argparse
import hashlib
from itertools import zip_longest
import json
import math
from pathlib import Path
import subprocess
import sys


GAME = "it-was-right-there"
# Pin the inputs too. The emitter reports checkpoints but not the actions it ran.
REFERENCE_SHA256 = "d066e04432c839af7efd9eff9e5a2b3326e0829a1bc0c1f076a147c5e9714d81"


def expected_points(script):
    round_id = 1
    for segment in [{"esperado": script["inicio"]}, *script["sequencia"]]:
        if segment.get("acao") == "R":
            round_id += 1
        point = segment["esperado"]
        yield {
            "round_id": round_id,
            "step": point["passo"],
            "xz": point["xz"],
            "status": point["status"],
        }


def observed_points(output, rate):
    reply = json.loads(output)
    data = reply["data"]
    if not (
        type(reply["schema"]) is int and reply["schema"] == 1
        and reply["ok"] is True
        and data["game_id"] == GAME
        and type(data["steps_per_second"]) is int
        and data["steps_per_second"] == rate
        and isinstance(data["checkpoints"], list)
    ):
        raise ValueError("invalid envelope")

    points = []
    for point in data["checkpoints"]:
        xz = point["xz"]
        if not (
            point["game_id"] == GAME and point["control"] == "commanded"
            and type(point["round_id"]) is int and point["round_id"] > 0
            and type(point["step"]) is int and point["step"] >= 0
            and point["status"] in ("em_jogo", "vitoria")
            and isinstance(xz, list) and len(xz) == 2
            and all(type(v) in (int, float) and math.isfinite(v) for v in xz)
        ):
            raise ValueError("invalid checkpoint")
        points.append({k: point[k] for k in ("round_id", "step", "xz", "status")})
    return points


def report(code, **fields):
    print(json.dumps({"ok": code == 0, **fields}, allow_nan=False))
    return code


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("reference", type=Path)
    args = parser.parse_args(argv)

    try:
        raw = args.reference.read_bytes().replace(b"\r\n", b"\n")
    except OSError:
        return report(2, reason="reference_unavailable")
    if hashlib.sha256(raw).hexdigest() != REFERENCE_SHA256:
        return report(2, reason="reference_mismatch")
    script = json.loads(raw)

    def run():
        output = subprocess.check_output(
            [str(args.binary.resolve()), "game", "replay"],
            stderr=subprocess.PIPE, timeout=30,
        )
        return observed_points(output, script["passos_por_segundo"])

    try:
        first, second = run(), run()
    except subprocess.CalledProcessError as error:
        return report(2, reason="engine_failed", engine_exit=error.returncode)
    except subprocess.TimeoutExpired:
        return report(2, reason="engine_timeout")
    except OSError:
        return report(2, reason="engine_unavailable")
    except (KeyError, TypeError, ValueError, OverflowError):
        return report(2, reason="invalid_replay")

    for index, (expected, a, b) in enumerate(zip_longest(expected_points(script), first, second)):
        if a != b:
            return report(1, reason="unstable_replay", index=index, expected=expected,
                          observed=a, repeated=b)
        if a != expected:
            return report(1, reason="checkpoint_divergence", index=index,
                          expected=expected, observed=a)
    return report(0, checkpoints=len(first), repeats=2)


if __name__ == "__main__":
    sys.exit(main())
