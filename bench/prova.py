"""Prova de IA: prepara pedidos de jogo, corrige o que um agente fez e soma as notas.

Só usa a biblioteca padrão. Não chama modelo nenhum. Veja o README.md ao lado.
"""
import argparse
import io
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile

BENCH = Path(__file__).resolve().parent
ROOT = BENCH.parent
TASKS = BENCH / "tarefas"
WORK = ROOT / "target" / "prova"
HIDDEN = "prova_escondida"
BUILD_LIMIT = 1800
PLAY_LIMIT = 300
# O que o agente gera ou configura e não faz parte do jogo.
IGNORED = ("target", "dist", "states", ".cargo", ".git", ".mcp.json")


def tasks():
    return sorted(folder.name for folder in TASKS.iterdir())


def read(path):
    return path.read_text(encoding="utf-8")


def write(path, text):
    path.write_text(text, encoding="utf-8", newline="\n")


def engine(revision, folder):
    """A engine desta revisão, sem a prova e sem o histórico, onde estão as respostas."""
    sha = subprocess.run(["git", "rev-parse", "--verify", f"{revision}^{{commit}}"], cwd=ROOT,
                         check=True, capture_output=True, text=True).stdout.strip()
    done = folder / "REVISAO"
    if done.exists() and read(done).strip() == sha:
        return sha
    raw = subprocess.run(["git", "archive", sha, "--", ".", ":(exclude)bench",
                          ":(exclude).github/workflows/prova.yml"],
                         cwd=ROOT, check=True, capture_output=True).stdout
    folder.mkdir(parents=True)
    with tarfile.open(fileobj=io.BytesIO(raw)) as tar:
        tar.extractall(folder, filter="data")
    write(done, sha + "\n")
    return sha


def put(project, source):
    """Troca o jogo por este, com as partes da engine que a primeira linha dele pede."""
    text = read(source)
    parts = re.match(r"// features: (.*)\n", text)[1].split(", ")
    manifest = project / "Cargo.toml"
    old = 'features = ["drawing"]'
    before = read(manifest)
    if old not in before:
        raise ValueError("o modelo do `cle new` mudou: ajuste `put`")
    write(manifest, before.replace(old, "features = " + json.dumps(["drawing", *parts])))
    write(project / "src/main.rs", text)


def create(engine_folder, project, env=None):
    subprocess.run(["cargo", "run", "--quiet", "--locked", "--manifest-path",
                    str(engine_folder / "Cargo.toml"), "-p", "cle", "--", "new", str(project)],
                   check=True, env=env)


def prepare(folder, revision):
    folder = folder.resolve()
    if ROOT == folder or ROOT in folder.parents:
        raise ValueError("escolha uma pasta fora do repositório: aqui dentro estão as respostas")
    if folder.exists() and any(folder.iterdir()):
        raise ValueError("a pasta precisa ser nova ou vazia")
    engine(revision, folder / "engine")
    for name in tasks():
        project = folder / name
        create(folder / "engine", project)
        start = TASKS / name / "inicio.rs"
        if start.exists():
            put(project, start)
        write(project / "PEDIDO.md", read(BENCH / "regras.md") + read(TASKS / name / "pedido.md"))
    print(f"prontos: {', '.join(tasks())}. Dê ao agente uma pasta e o PEDIDO.md dela.")


def expected(task):
    return re.findall(r"#\[test\]\nfn (\w+)", read(TASKS / task / "correcao.rs"))


def results(names, output):
    """De cada teste, None quando passou ou por que não. O que não rodou não passou."""
    passed = set(re.findall(rf"^test {HIDDEN}::(\w+) \.\.\. ok$", output, re.M))
    blocks = re.findall(rf"^---- {HIDDEN}::(\w+) stdout ----\n(.*?)(?=^---- |^failures:|\Z)",
                        output, re.M | re.S)
    why = {}
    for name, text in blocks:
        message = re.search(r"panicked at [^\n]*\n(.*?)(?=\nnote: |\Z)", text, re.S)
        why[name] = (message[1] if message else text).strip()[:500]
    return {name: None if name in passed else why.get(name, "não terminou") for name in names}


def copy_game(project, game):
    """O jogo ao lado da engine original, qualquer que seja a engine que o agente usou."""
    if game.exists():
        shutil.rmtree(game)
    # `copyfile` não guarda a hora do arquivo: com a hora antiga, o Cargo acharia que o jogo
    # de outra tentativa, já compilado, é este.
    shutil.copytree(project, game, ignore=shutil.ignore_patterns(*IGNORED),
                    copy_function=shutil.copyfile)
    manifest = game / "Cargo.toml"
    pattern = r'(package = "cryless-engine", path = )("[^"]*"|\'[^\']*\')'
    text, found = re.subn(pattern, r'\1"../engine/crates/engine"', read(manifest))
    if found != 1:
        raise ValueError("o Cargo.toml do jogo não usa a engine como no modelo")
    write(manifest, text)


def play(project, task, home, env):
    """Compila o jogo com os testes escondidos e devolve o resultado de cada um."""
    names, game = expected(task), home / "jogo"
    try:
        copy_game(project, game)
        write(game / "src" / f"{HIDDEN}.rs",
              read(BENCH / "comum.rs") + read(TASKS / task / "correcao.rs"))
        with open(game / "src/main.rs", "a", encoding="utf-8", newline="\n") as main:
            main.write(f"\n#[cfg(test)]\nmod {HIDDEN};\n")
    except (OSError, ValueError) as error:
        return dict.fromkeys(names, f"não é um jogo do modelo: {type(error).__name__}: "
                                    f"{error if isinstance(error, ValueError) else error.strerror}")
    try:
        build = subprocess.run(["cargo", "test", "--no-run", "--message-format=json"], cwd=game,
                               env=env, capture_output=True, encoding="utf-8", errors="replace",
                               timeout=BUILD_LIMIT)
    except subprocess.TimeoutExpired:
        return dict.fromkeys(names, "a compilação passou do limite")
    messages = [json.loads(line) for line in build.stdout.splitlines() if line.startswith("{")]
    if build.returncode:
        errors = [m["message"]["rendered"] for m in messages if m["reason"] == "compiler-message"
                  and m["message"]["level"] == "error"]
        reason = errors[0] if errors else build.stderr.strip()[-500:]
        return dict.fromkeys(names, "não compila: " + reason[:500])
    binary = next(m["executable"] for m in messages if m["reason"] == "compiler-artifact"
                  and m["profile"]["test"] and "bin" in m["target"]["kind"])
    # O próprio programa de teste, sem o Cargo no meio: assim o limite de tempo o encerra.
    # Um teste de cada vez, porque um jogo com `static` os misturaria.
    try:
        run = subprocess.run([binary, f"{HIDDEN}::", "--test-threads=1"], cwd=game, env=env,
                             capture_output=True, timeout=PLAY_LIMIT).stdout
    except subprocess.TimeoutExpired as stopped:
        run = stopped.stdout or b""
    return results(names, run.decode("utf-8", "replace").replace("\r\n", "\n"))


def build_env():
    return {**os.environ, "CARGO_TARGET_DIR": str(WORK / "target"), "RUST_BACKTRACE": "0"}


def grade(project, agent, out):
    project = project.resolve()
    task = project.name
    if task not in tasks():
        raise ValueError(f"a pasta do jogo precisa ter o nome da tarefa: {', '.join(tasks())}")
    revision = read(project.parent / "engine/REVISAO").strip()
    if not re.fullmatch(r"[0-9a-f]{40}", revision):
        raise ValueError("engine/REVISAO não tem uma revisão")
    home = WORK / revision
    engine(revision, home / "engine")
    found = play(project, task, home, build_env())
    result = {"tarefa": task, "agente": agent, "engine": revision[:12],
              "passou": sum(why is None for why in found.values()), "total": len(found),
              "falhas": {name: why for name, why in found.items() if why is not None}}
    line = json.dumps(result, ensure_ascii=False)
    if out:
        with open(out, "a", encoding="utf-8", newline="\n") as file:
            file.write(line + "\n")
    print(line)


def summary(lines):
    """Uma linha por agente, engine e tarefa: jogos inteiros certos e testes certos."""
    groups = {}
    for one in map(json.loads, lines):
        groups.setdefault((one["agente"], one["engine"], one["tarefa"]), []).append(one)
    table = ["| Agente | Engine | Tarefa | Jogos certos | Testes certos |",
             "| --- | --- | --- | --- | --- |"]
    for (agent, revision, task), all_runs in sorted(groups.items()):
        whole = sum(one["passou"] == one["total"] for one in all_runs)
        passed, total = (sum(one[key] for one in all_runs) for key in ("passou", "total"))
        table.append(f"| {agent} | {revision} | {task} | {whole}/{len(all_runs)} | "
                     f"{passed}/{total} |")
    return "\n".join(table)


def selftest(only):
    """O gabarito passa em tudo, o começo não passa, e cada teste pega o defeito plantado."""
    env, problems = build_env(), []
    home = WORK / "conferencia"
    if home.exists():
        shutil.rmtree(home)
    engine("HEAD", home / "engine")
    for task in only or tasks():
        project, folder = home / "projetos" / task, TASKS / task
        create(home / "engine", project, env)
        start = folder / "inicio.rs"
        blank = read(project / "Cargo.toml")
        if start.exists():
            put(project, start)
        if any(play(project, task, home, env).values()):
            print(f"{task}: o começo não passa em tudo, como deve ser")
        else:
            problems.append(f"{task}: o começo já passa em tudo")
        write(project / "Cargo.toml", blank)
        put(project, folder / "gabarito.rs")
        answer = read(project / "src/main.rs")
        for name, why in play(project, task, home, env).items():
            if why is not None:
                problems.append(f"{task}: o gabarito falha em {name}: {why}")
        defects = json.loads(read(folder / "defeitos.json"))
        if sorted(defects) != sorted(expected(task)):
            problems.append(f"{task}: cada teste precisa de um defeito em defeitos.json")
        for name, (old, new) in defects.items():
            if answer.count(old) != 1:
                problems.append(f"{task}: {old!r} não aparece uma vez só no gabarito")
                continue
            write(project / "src/main.rs", answer.replace(old, new))
            why = play(project, task, home, env).get(name)
            if why is None or why.startswith("não "):
                problems.append(f"{task}: {name} não pega o defeito plantado: {why}")
            else:
                print(f"{task}: {name} pega o defeito: {why.splitlines()[0]}")
    for problem in problems:
        print("ERRO", problem)
    return not problems


def main():
    # No Windows, a saída redirecionada não é UTF-8 por padrão.
    sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("preparar", help="cria um jogo por tarefa, para um agente fazer")
    one.add_argument("pasta", type=Path)
    one.add_argument("--engine", default="HEAD", help="revisão da engine")
    one = commands.add_parser("corrigir", help="joga o que o agente fez e dá a nota")
    one.add_argument("jogo", type=Path)
    one.add_argument("--agente", required=True, help="nome que vai na nota")
    one.add_argument("--saida", type=Path, help="arquivo que recebe mais esta linha")
    one = commands.add_parser("somar", help="faz a tabela das notas")
    one.add_argument("notas", type=Path)
    one = commands.add_parser("conferir", help="confere a própria prova")
    one.add_argument("tarefas", nargs="*")
    args = parser.parse_args()
    try:
        if args.command == "preparar":
            prepare(args.pasta, args.engine)
        elif args.command == "corrigir":
            grade(args.jogo, args.agente, args.saida)
        elif args.command == "somar":
            print(summary(read(args.notas).splitlines()))
        elif not selftest(args.tarefas):
            sys.exit(1)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f"erro: {error}")


if __name__ == "__main__":
    main()
