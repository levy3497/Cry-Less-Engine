# ADR 0052 — Atrito e restituição

> **Estado da implementação:** Proposta junto do código; regras na [referência de cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md).

- Estende o [ADR 0039](0039-dynamic-bodies.md).

## Contexto

Todo corpo tinha o mesmo atrito e nenhum quicava. Não dava para fazer gelo, borracha ou uma bola.

## Decisão

`friction` (0 a 2) e `restitution` (0 a 1) opcionais nos colisores `static` e `dynamic`, também em modelos. Omitidos, valem os padrões do Rapier já em uso (0,5 e 0), com a média dos dois lados no contato. Ator cinemático e sensores não os aceitam.

## Migração

Cenas atuais não mudam. Um binário anterior recusa os campos novos.

## Alternativas consideradas

- Materiais físicos nomeados: uma indireção a mais sem caso que a peça.
- Regra de combinação configurável: fica para quando a média não bastar.

## Critério

Uma caixa com restituição quica; sem ela, não. Numa rampa de 20 graus, a caixa fica com o padrão e desliza sem atrito. Valores fora da faixa são recusados.
