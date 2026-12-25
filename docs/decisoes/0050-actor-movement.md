# ADR 0050 — Queda, pulo e diagonal do ator

> **Estado da implementação:** Integrada; opções de movimento são explícitas e não alteram os defaults de cenas existentes.

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0017](0017-entity-colliders.md).

## Contexto

O ator só andava em um eixo por vez, preso a uma sondagem de chão de 3 mm por passo. Não caía nem pulava.

## Decisão

Três opções em `physics`, todas ausentes por padrão:

- `gravity_m_s2` (0,1 a 100): o ator acumula velocidade vertical, limitada a 100 m/s. No chão vale a mesma sondagem de antes; um teto zera a subida.
- `jump_m_s` (0,1 a 100, exige gravidade): velocidade inicial do pulo. O pedido vale só para o passo seguinte e só com o ator apoiado; no ar é descartado.
- `diagonal`: duas direções juntas, com o módulo de `speed_m_s`. Sem a opção, vale o eixo horizontal, como antes.

`game.step` aceita as direções `WA`, `WD`, `SA`, `SD` e `jump`. No teclado, Espaço pula, salvo se o projeto ligar `Space` a uma ação. Com gravidade, o relatório traz `grounded` e `vertical_speed_m_s`.

## Alternativas consideradas

- Ator como corpo dinâmico: perderia o controle cinemático de rampas e obstáculos.
- Gravidade sempre ligada: mudaria cenas existentes.
- Pulo como ação do programa: misturaria movimento com regra de jogo.

## Consequências

- Cenas sem as opções não mudam.
- Sem pulo duplo, tolerância na beirada ou pulo de altura variável.
- A câmera que segue o ator também sobe e desce.
- Sem chão, o ator para no limite do mundo (y = -1000).
- A cena sem física (`walk`) continua sem diagonal.

## Critério

O ator cai de uma beirada, pula do chão e não no ar, e a mesma sequência repete as mesmas posições. Sem as opções, nada muda.
