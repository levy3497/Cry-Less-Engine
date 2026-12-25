# ADR 0061 — Patrulha sólida

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0048](0048-patrol.md) e o [ADR 0017](0017-entity-colliders.md).

## Contexto

Só sensores patrulhavam. Não havia plataforma, elevador nem porta que se movesse sozinha.

## Decisão

- Um objeto de `physics.patrols` aceita colisor `kinematic`. Fora do ator, só um objeto patrulhado pode ser `kinematic`.
- A cada tick ele se move antes do ator. Se o ator estava em cima ou fica dentro dele, o ator recebe o mesmo deslocamento, até onde os outros sólidos deixam.
- Corpos dinâmicos no caminho são empurrados pelo solver de contato.
- A posição continua função só do tick.

## Limites conhecidos

- Caixas apoiadas na plataforma não são carregadas.
- Não há esmagamento: o ator prensado contra uma parede fica sobreposto.

## Migração

Cenas existentes não mudam: `kinematic` fora do ator era recusado. Um binário anterior recusa a cena.

## Critério

A plataforma leva o ator, o bloco o empurra, o resultado independe do tamanho do lote e o reinício volta ao começo.
