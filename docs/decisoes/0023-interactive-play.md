# 0023 — Jogo interativo de projeto

> **Estado da implementação:** Integrada. O [0031](0031-remove-grid-game.md) removeu o jogo embutido; o [0029](0029-screen-text.md) acrescentou texto e o [0050](0050-actor-movement.md) trouxe diagonal/pulo opcionais.

Estado original: Proposta, 2026-12-22. Complementa 0018 e 0022.

## Decisao

`cryless game play --project DIR [--backend vulkan|dx12]` abre a cena de startup no caminho de `run.start` comandado e o teclado passa a ser o cliente. WASD e setas dao uma direcao por vez, com o eixo horizontal na frente e teclas opostas anuladas. Os `bindings` do programa disparam acoes e tem precedencia sobre as teclas do motor. R reinicia quando nao esta em um binding e, com a rodada terminada, mesmo que esteja, Esc e fechar a janela encerram com sucesso.

O relogio comeca na primeira tecla de direcao ou binding e para no outcome. Janela suspensa pausa e solta as teclas. `game play` sem `--project` continua abrindo o exemplo embutido.

## Alternativas consideradas

Estender `run.start` hibrido com movimento manteria a necessidade de pedidos JSON para abrir o jogo.

## Limites

Nao ha remapeamento de movimento, diagonal, mouse, controle nem texto na tela. O resultado aparece no titulo da janela. As regras de teclas declaradas em `rules.keys` valem apenas no exemplo embutido.
