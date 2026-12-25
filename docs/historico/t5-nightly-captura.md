# Captura e estabilidade na T5 Nightly

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

A T5 Nightly foi integrada no [PR #6](https://github.com/levy3497/Cry-Less-Engine/pull/6). O [PR #10](https://github.com/levy3497/Cry-Less-Engine/pull/10) corrigiu a preparação da bancada histórica e ajustou a comparação de Pair no limite do piso. As regressões da bancada passaram em Linux com Vulkan por software.

## Escopo

- Preservar a publicação completa de capturas e os prazos do contrato de sessão.
- Exercitar erros de destino, perda de janela e retomada com regressões reproduzíveis.
- Comparar a rota padrão de captura com alternativas experimentais sem alterar o padrão sem revisão.
- Verificar Wayland e X11 separadamente e indicar os limites da cobertura automatizada.

## Aceite

A mudança precisa preservar o roteiro da partida (removido em 12/2026), os testes de sessão e o [contrato de recuperação](../decisoes/0010-run-recovery.md). Resultados públicos devem vir de testes reproduzíveis ou da CI, sem artefatos brutos, perfis ou dados de computadores pessoais.
