# ADR 0059 — Ação de impulso

> **Estado da implementação:** Proposta junto do código; regras na [referência de cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- Estende o [ADR 0039](0039-dynamic-bodies.md).

## Contexto

Um corpo dinâmico só se movia se o ator o empurrasse. Não havia chute, lançamento nem explosão.

## Decisão

- A ação ganha `impulse: [objeto, [x, y, z]]`, em newton-segundos, aplicado uma vez pelo centro de massa.
- O objeto precisa ter colisor `dynamic`; o valor vai de −10000 a 10000 por eixo.
- Vale no passo de física seguinte ao tick da ação. Objeto ausente ignora o impulso.
- Tecla, gatilho, temporizador e `timeline` podem pedir.

## Migração

Campo opcional; cenas atuais não mudam. Um binário anterior recusa cenas com o campo.

## Alternativas consideradas

- Definir velocidade: ignora a massa, que a cena já declara.
- Impulso com ponto de aplicação ou torque: sem consumidor.

## Critério

A caixa se move só depois da ação, igual em lotes de 1 e 60 ticks, e volta ao lugar no reinício. Alvo que não é dinâmico é recusado.
