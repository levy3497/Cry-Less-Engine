# Repetir uma partida

`tools/replay.py` grava uma sequência de comandos com o resumo do estado e dos eventos após cada um, e depois a repete do zero para achar a primeira divergência. Usa só a [sessão](../referencia/mcp.md), sem janela nem GPU.

`commands.json` lista operações de jogo sem `run_id`, `round_id` e `expected_step`:

```json
[{"op":"game.step","direction":"D","steps":60},
 {"op":"game.action","action":"interact","steps":1},
 {"op":"game.reset"}]
```

```sh
python -B tools/replay.py record target/debug/cryless meu-projeto commands.json replay.json
python -B tools/replay.py check target/debug/cryless meu-projeto replay.json
```

`check` avisa quais arquivos do projeto mudaram e para no primeiro comando cujo resultado difere. Reinício e troca de cena iniciam outro histórico de eventos, marcado no resumo como fronteira. Se um comando gerar mais eventos do que o histórico retém, a ferramenta falha: use comandos mais curtos.

Limites: só controle comandado e sem janela; progresso persistente do projeto ([ADR 0036](../decisoes/0036-saved-progress.md)) não é isolado e pode causar divergência; resultados entre plataformas não são garantidos.
