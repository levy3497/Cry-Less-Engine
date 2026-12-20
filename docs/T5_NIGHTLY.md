# Captura e estabilidade: proposta de trabalho

A branch Nightly contém alterações em revisão. Elas não descrevem capacidades disponíveis na branch principal. Consulte o [roadmap](ROADMAP.md) para o estado público da engine.

## Escopo

- Preservar a publicação completa de capturas e os prazos do contrato de sessão.
- Exercitar erros de destino, perda de janela e retomada com regressões reproduzíveis.
- Comparar a rota padrão de captura com alternativas experimentais sem alterar o padrão sem revisão.
- Verificar Wayland e X11 separadamente e indicar os limites da cobertura automatizada.

## Aceite

A mudança precisa preservar o [roteiro da partida](games/it-was-right-there/VALIDACAO.md), os testes de sessão e o [contrato de recuperação](adr/0010-run-recovery.md). Resultados públicos devem vir de testes reproduzíveis ou da CI, sem artefatos brutos, perfis ou dados de computadores pessoais.
