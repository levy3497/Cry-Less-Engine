# Verificação funcional da Cry Less Engine

Siga o [guia de instalação](instalacao.md) e use um checkout limpo da revisão que deseja verificar. Da raiz, rode:

```
cargo build --locked
cargo test --workspace --locked
cargo run --locked -- game auto --project examples/projects/werewolf-walk --headless
```

A execução autônoma não exige uma janela. Para testar a partida interativa, abra o [exemplo Reach](../../examples/projects/reach/README.md) e siga o [guia MCP](../referencia/mcp.md). Consulte o [workflow](../../.github/workflows/ci.yml) para conhecer a cobertura automatizada.

## Relatar uma falha

Informe somente a revisão, o comando, o resultado esperado e o resultado observado em um [relato mínimo](../../.github/ISSUE_TEMPLATE/bug_report.md). Acrescente o sistema ou backend apenas se for relevante. Não anexe dumps, logs brutos, relatórios de coleta, capturas do desktop ou informações do dispositivo.
