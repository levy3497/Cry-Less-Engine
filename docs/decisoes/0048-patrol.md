# ADR 0048 — Patrulha

> **Estado da implementação:** Integrada; patrulha por pontos não equivale a navegação ou busca de caminho.

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0017](0017-entity-colliders.md) e o [ADR 0044](0044-counters-and-conditions.md).

## Contexto

Só o ator e as caixas empurradas se moviam. Não havia inimigo.

## Decisão

`physics.patrols` (até 16): `entity`, `to` (1 a 16 pontos) e `speed_m_s`. O objeto sai do lugar declarado, passa pelos pontos e volta, em laço. A posição é função só do passo, então replay e reinício concordam. O colisor, se houver, é um `sensor` (ou `kinematic`, [ADR 0061](0061-kinematic-patrols.md)) e anda junto; um gatilho decide o que o toque faz. O relatório traz `patrols`.

## Alternativas consideradas

- Perseguir o ator: pede navegação em volta de obstáculos. Fica para depois.
- Corpo sólido em movimento: empurraria o ator e as caixas; exige outra regra de colisão.

## Consequências

- O inimigo atravessa paredes: o autor traça o caminho.
- Ele não gira para onde anda.
- Fora do jogo (`remove`), não toca; ao voltar, está onde o relógio manda.
- Projetos antigos não mudam.

## Critério

A patrulha passa pelos mesmos pontos nos mesmos passos; tocar nela perde.
