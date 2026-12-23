"""Record and re-run a headless game through the public session protocol.

    python -B tools/replay.py record BINARY PROJECT commands.json replay.json
    python -B tools/replay.py check  BINARY PROJECT replay.json

commands.json is a list of game operations without run_id, round_id or
expected_step, for example [{"op":"game.step","direction":"D","steps":60}].
`check` starts from zero and stops at the first command whose observable state
or events differ. See docs/guias/replay.md.
"""
import hashlib
import json
import subprocess
import sys
from pathlib import Path


def digest(value):
    text = json.dumps(value, sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(text.encode()).hexdigest()


def inputs(project):
    """Every file the manifest and its scenes can read; captures are output."""
    return {path.relative_to(project).as_posix(): hashlib.sha256(path.read_bytes()).hexdigest()
            for path in sorted(project.rglob("*"))
            if path.is_file() and path.suffix != ".ppm"}


def anonymous(value):
    """Run IDs differ on every execution."""
    if isinstance(value, dict):
        return {k: anonymous(v) for k, v in value.items() if k != "run_id"}
    if isinstance(value, list):
        return [anonymous(v) for v in value]
    return value


def play(binary, project, commands):
    """Yields one digest before the first command and one after each."""
    command = [binary, "session", "--project", project, "--captures", project / "replay-shots",
               "--role", "author"]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          encoding="utf-8") as process:
        def call(op, **args):
            process.stdin.write(json.dumps(dict(schema=1, request_id="replay", op=op, **args)) + "\n")
            process.stdin.flush()
            reply = json.loads(process.stdout.readline())
            if not reply["ok"] and reply["error"]["code"] != "event_generation":
                raise SystemExit(f"{op} failed: {json.dumps(reply['error'])}")
            return reply.get("data")

        project_id = call("project.open")["project_id"]
        scene_id = call("scene.state", project_id=project_id)["scene_id"]
        run_id = call("run.start", project_id=project_id, scene_id=scene_id,
                      control="commanded", headless=True)["run_id"]
        cursor = None

        def observe():
            nonlocal cursor
            state = call("game.state", run_id=run_id)
            events = []
            while True:
                page = call("game.events", run_id=run_id, limit=128,
                            **({"cursor": cursor} if cursor else {}))
                if page is None:
                    # A reset or a new scene starts another history: a boundary.
                    cursor = None
                    events.append("boundary")
                    continue
                if page["dropped"]:
                    raise SystemExit("events were dropped; use shorter commands")
                cursor = page["next"]
                events += page["events"]
                if len(page["events"]) < 128:
                    break
            return state, digest(anonymous([state, events]))

        state, seen = observe()
        yield seen
        for entry in commands:
            args = dict(entry, run_id=run_id)
            op = args.pop("op")
            args.update(round_id=state["round_id"], expected_step=state["step"])
            call(op, **args)
            state, seen = observe()
            yield seen


def main(mode, binary, project, source, target=None):
    binary, project = Path(binary).resolve(), Path(project).resolve()
    saved = json.loads(Path(source).read_text(encoding="utf-8"))
    if mode == "record":
        replay = dict(replay=1, inputs=inputs(project), commands=saved,
                      digests=list(play(binary, project, saved)))
        Path(target).write_text(json.dumps(replay, indent=1) + "\n", encoding="utf-8")
        return
    assert mode == "check" and saved.get("replay") == 1, "not a replay file"
    now = inputs(project)
    changed = sorted(k for k in now.keys() | saved["inputs"].keys() if now.get(k) != saved["inputs"].get(k))
    if changed:
        print("inputs changed: " + ", ".join(changed))
    for index, (seen, wanted) in enumerate(zip(play(binary, project, saved["commands"]), saved["digests"],
                                               strict=True)):
        if seen != wanted:
            where = "at the start" if index == 0 else f"after command {index - 1}: {json.dumps(saved['commands'][index - 1])}"
            raise SystemExit(f"first divergence {where}")
    print(f"same result over {len(saved['commands'])} commands")


if __name__ == "__main__":
    main(*sys.argv[1:])
