# AI benchmark

Measures whether an agent can make games with the engine. There are five small requests; each has hidden tests that play the result, with nobody watching. The benchmark calls no model: you run the agent.

| Task | What it requires |
| --- | --- |
| `coleta` | walking, picking up, counting on screen and ending |
| `porta` | walls, a key, distance and the locked warning |
| `conserto` | finding and fixing the defect of an existing game |
| `pausa` | title, menu, pause and quitting |
| `perseguir` | an enemy that goes around, damage with an interval, ending and restart |

## Use

Needs Python 3.12 or newer and what the [installation](../docs/guides/installation.md) asks for. At the repository root:

```sh
python bench/prova.py preparar ../attempt-1
```

The folder receives a copy of the engine, without this benchmark, and one game per task with its `PEDIDO.md`. Open the agent inside a task folder, with the MCP already in `.mcp.json`, and ask: "Do what PEDIDO.md says". When it stops:

```sh
python bench/prova.py corrigir ../attempt-1/porta --agente model-name --saida notas.jsonl
python bench/prova.py somar notas.jsonl
```

The score is how many tests passed, and `falhas` says what each one saw. What counts most is "jogos certos" (correct games): those that passed everything.

## For the score to count

- A model varies from run to run: make at least three attempts of each task, each in a new folder.
- The agent cannot see this repository, neither on disk nor on the internet: the answers are here. Say in the score whether it had network access.
- Compare only scores from the same engine and with the same time or cost limit, and write down both.
- The grader builds and runs the agent's code on this computer. If you do not trust the agent, use a separate machine.
- The score measures rules, not beauty: looks, sound and models are left out. It also does not resist an agent that wants to cheat, such as a game that behaves differently under test.

## Changing the benchmark

Each folder of `tarefas/` has the `pedido.md`, the tests in `correcao.rs`, a `gabarito.rs` (answer key) that passes them all and, in `defeitos.json`, one swap in the answer key that each test must catch. `inicio.rs` is the starting game, when it is not that of `cle new`.

```sh
python bench/prova.py conferir porta
```

It checks that the start does not pass, that the answer key passes and that each test catches its defect. Without a name, it does all. [CI](../.github/workflows/prova.yml) runs this when the benchmark changes and on every engine change on `next`. The request must say everything the tests demand: if an agent fails on something the request did not say, the benchmark is at fault.
