# 0038 — Troca de clipe com transição

> **Estado da implementação:** Integrada. Consulte [animação](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/animacao.md).

Estado original: Proposta, 2026-12-22.

## Contexto

`playback` fixa um clipe por entidade e nenhuma ação o troca. Andar, parar e virar pedem troca sem salto de pose.

## Decisão

- Uma ação aceita `play`, com `entity`, `clip`, e opcionalmente `mode`, `rate` e `blend`. Só vale para entidade com `playback` e clipe existente no rig; o resto é `invalid_program`.
- `blend` vai de 1 a 600 ticks. Sem ele a pose corta.
- O clipe novo começa na fase zero no tick da ação. O anterior continua tocando durante a mistura. Rotação usa slerp e translação usa interpolação linear, por joint. O peso é linear.
- Uma troca no meio de outra empilha uma camada sobre a mistura atual, então a pose não salta. São no máximo 4 camadas; além disso a ação é recusada com `action_blocked`, e uma marcação no tempo é pulada. Camada com peso total descarta as de baixo.
- Pedir o clipe, modo e velocidade que já estão no topo não reinicia nada. `once` reinicia.
- Para parar, use um clipe parado ou `mode: rest`, que mistura até a pose de ligação.
- Reset volta ao `playback` autorado. O relatório ganha `clips` em projetos que declaram `play`.

## Alternativas

Congelar a pose misturada ao trocar pede guardar poses no estado da partida. Recusar qualquer troca durante outra deixa o controle travado. Peso com curva suave fica para quando um caso pedir.

## Consequências

A mistura roda no CPU, como a pose. Cada camada é uma amostragem a mais, limitada a quatro por entidade. Projetos sem `play` não mudam.
