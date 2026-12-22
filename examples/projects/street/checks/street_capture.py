import tempfile, json, subprocess, shutil
from pathlib import Path
from contextlib import contextmanager

@contextmanager
def capture_scene():
    with tempfile.TemporaryDirectory() as t:
        root = Path(t)
        shutil.copytree('examples/projects/street', root / 'project')
        f = root / 'project/scene-avenue.json'
        j = json.loads(f.read_text())

        def pair(shadows, backend):
            j['state']['sun']['shadows'] = shadows
            f.write_text(json.dumps(j))
            p = subprocess.Popen([str(Path('target/release/cryless.exe').resolve()), 'session', '--project', str(root / 'project'), '--captures', str(root / 'shots'), '--backend', backend, '--role', 'evaluator'], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)

            def req(op, **args):
                p.stdin.write(json.dumps(dict(schema=1, op=op, request_id='x', **args)) + '\n')
                p.stdin.flush()
                r = json.loads(p.stdout.readline())
                assert r['ok'], r
                return r['data']
            try:
                req('project.open')
                rid = req('run.start', project_id='street', scene_id='avenue', control='commanded')['run_id']

                def shot():
                    path = root / 'shots' / req('run.capture', run_id=rid)['path']
                    return path.read_bytes().split(b'\n', 3)[3]
                a = shot()
                req('game.step', run_id=rid, round_id=1, expected_step=0, steps=30, direction='neutral')
                b = shot()
                req('game.reset', run_id=rid, round_id=1, expected_step=30)
                assert a == shot()
                return (a, b)
            finally:
                p.stdin.close()
                p.wait()
        yield (j, pair)
