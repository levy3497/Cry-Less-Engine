"""Select a lighter CI path: inert Markdown only or, on next, the new engine only."""
import os
from pathlib import Path, PurePosixPath
import subprocess
import tomllib


# The MCP schema test of the old engine reads these.
OLD_ENGINE_DOCS = {"docs/guias/agentes.md", "docs/referencia/cena.schema.json"}


def git(*args):
    return subprocess.run(["git", *args], check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE).stdout


def is_doc(path):
    p = PurePosixPath(path)
    if p.suffix != ".md":
        return False
    # The MCP schema test consumes the agent guide as test input.
    if path.casefold() == "docs/guias/agentes.md" or p.name.casefold() == "agents.md":
        return False
    return (
        path in {"README.md", "CONTRIBUTING.md"}
        or p.parts[0] == "docs"
        or (p.parts[0] == "examples" and p.name == "README.md")
        or path == ".github/PULL_REQUEST_TEMPLATE.md"
        or p.parts[:2] == (".github", "ISSUE_TEMPLATE")
    )


def is_new_engine(path):
    if path.casefold() in OLD_ENGINE_DOCS:
        return False
    return is_doc(path) or path in ("Cargo.lock", "Cargo.toml") or path.startswith(("crates/", "docs/"))


def markdown_paths(raw, accept=is_doc):
    """Reject unknown records, symlinks, executable files and paths not accepted."""
    if not raw or not raw.endswith(b"\0"):
        return None
    records = raw[:-1].split(b"\0")
    if len(records) % 2:
        return None
    changed = []
    for header, name in zip(records[::2], records[1::2]):
        fields = header.split()
        if len(fields) != 5 or not fields[0].startswith(b":"):
            return None
        old_mode, new_mode, _, _, status = fields
        if (old_mode[1:] not in (b"100644", b"000000")
                or new_mode not in (b"100644", b"000000")
                or status not in (b"A", b"M", b"D")):
            return None
        path = name.decode("utf-8")
        if not accept(path):
            return None
        changed.append((path, status))
    return changed


def choose_base(event, before, pr_base):
    if event == "pull_request":
        # Actions checks out the synthetic merge commit. Test its actual delta
        # against the event's base, not a possibly stale head-only diff.
        parents = git("rev-list", "--parents", "-n", "1", "HEAD").decode().split()
        if len(parents) == 3 and parents[1] == pr_base:
            return pr_base
    elif event == "push":
        if len(before) == 40 and all(c in "0123456789abcdef" for c in before) and before != "0" * 40:
            try:
                git("cat-file", "-e", before + "^{commit}")
            except subprocess.CalledProcessError:
                git("fetch", "--quiet", "--depth=1", "origin", before)
            return before
    return None


def detect(accept=is_doc):
    try:
        base = choose_base(os.getenv("GITHUB_EVENT_NAME", ""),
                           os.getenv("BEFORE", ""), os.getenv("PR_BASE", ""))
        if base:
            changes = markdown_paths(git("diff", "--raw", "--no-renames", "-z", base, "HEAD"), accept)
            if changes:
                return base, changes
    except (OSError, ValueError, subprocess.CalledProcessError):
        pass
    return None


def only_adds_profiles(base):
    """The root manifest is shared: it may only gain `profile.dev.package` entries."""
    try:
        old, new = (tomllib.loads(git("show", f"{r}:Cargo.toml").decode()) for r in (base, "HEAD"))
        before, after = (m["profile"]["dev"].pop("package", {}) for m in (old, new))
    except (KeyError, ValueError, subprocess.CalledProcessError):
        return False
    return old == new and all(after.get(name) == value for name, value in before.items())


def new_engine_only():
    """Only next may skip the old engine; main always runs everything."""
    # GITHUB_BASE_REF is the target of a pull request and empty on a push.
    target = os.getenv("GITHUB_BASE_REF") or os.getenv("GITHUB_REF_NAME")
    if target != "next":
        return False
    found = detect(is_new_engine)
    if not found:
        return False
    base, changes = found
    return all(path != "Cargo.toml" for path, _ in changes) or only_adds_profiles(base)


def main():
    candidate = detect()
    new_only = not candidate and new_engine_only()
    if candidate:
        base, changes = candidate
        # A cheap, actual validation, not an unconditional success. An error
        # here fails each required check instead of pretending docs are valid.
        git("diff", "--check", base, "HEAD")
        for path, status in changes:
            if status != b"D":
                content = Path(path).read_text(encoding="utf-8")
                if "\0" in content:
                    raise ValueError(f"NUL byte in Markdown: {path}")
        print(f"Validated {len(changes)} Markdown change(s); runtime checks not applicable.")
    elif new_only:
        print("Only the new engine changed; the old engine is not built or tested.")
    else:
        print("Full CI required (non-documentation change or uncertain comparison).")
    with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as out:
        out.write(f"docs_only={'true' if candidate else 'false'}\n")
        out.write(f"new_only={'true' if new_only else 'false'}\n")


if __name__ == "__main__":
    main()
