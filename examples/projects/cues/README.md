# Cues

O manifesto associa `rise` e `fall` a dois arquivos WAV sintéticos de 150 ms. Ações `first` e `second` publicam os nomes no histórico. O modo headless valida os mesmos recursos e eventos sem tocar áudio. Os sons foram gerados para a fixture e seguem a licença MIT do repositório.

Abra a sessão local com:

```sh
cargo run --locked -- session --project examples/projects/cues --captures target/captures
```

Use `project.open`, `run.start` com a cena `room` e controle `commanded`, depois `game.action`. Consulte a [referência MCP](../../../docs/referencia/mcp.md#projetos-com-ações) para os argumentos e a forma headless.
