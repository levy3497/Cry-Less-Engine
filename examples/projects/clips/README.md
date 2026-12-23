# Clips

Fixture sintética para testar dois atores com o mesmo rig. O GLB contém três triângulos e três joints. `turn` gira um joint filho. `reach` translada o pai e o filho. O terceiro joint e seu triângulo ficam fixos. O ator esquerdo mantém o fim do clip após um segundo. O direito repete.

Abra o projeto pelo modo de sessão e acione `wait` com 30 passos de cada vez. Aos 60 passos, o ator direito volta à pose do começo e o esquerdo permanece na pose final. Reset restaura as duas fases. O GLB sintético foi criado para este projeto e usa a licença MIT do repositório.

Abra a sessão local com:

```sh
cargo run --locked -- session --project examples/projects/clips --captures target/captures
```

Use `project.open`, `run.start` com a cena `room` e controle `commanded`, depois `game.action`. Consulte a [referência MCP](../../../docs/referencia/mcp.md#projetos-com-ações) para os argumentos e a forma headless.
