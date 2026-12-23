# ADR 0062 — Controle alternado entre atores

> **Estado da implementação:** Proposta junto do código; controle alternado escolhido pelo mantenedor.

- Estende o [ADR 0017](0017-entity-colliders.md), o [ADR 0049](0049-game-logic.md) e o [ADR 0050](0050-actor-movement.md).

## Contexto

Havia um ator só. Jogos de troca de personagem e quebra-cabeças cooperativos de um jogador precisam de mais.

## Decisão

- A ação ganha `control: "objeto"`. O alvo precisa de colisor `kinematic` habilitado, sem patrulha, e não pode ser removido de cena.
- `physics.actor` continua sendo quem começa e quem volta no reinício.
- A troca vale do tick seguinte. Entrada, pulo, gatilhos sem `by`, `object` do relatório e câmera que segue passam ao novo ator, com o mesmo enquadramento.
- Quem espera fica onde parou, como obstáculo sólido. Cada um guarda os sensores em que está, sem repetir entrada ou saída na volta.

## Limites conhecidos

- Ator em espera não cai, não é levado por plataforma e não dispara gatilhos.

## Migração

Campo opcional; cenas existentes não mudam. Um binário anterior recusa a cena.

## Alternativas consideradas

- Atores simultâneos com entradas próprias: muda o contrato de `game.step`, sem consumidor.

## Critério

Após a troca só o novo ator se move e dispara gatilhos, o anterior fica no lugar, e o reinício devolve a entrada ao primeiro. Alvo não cinemático é recusado.
