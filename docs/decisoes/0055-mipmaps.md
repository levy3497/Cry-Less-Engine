# ADR 0055 — Mipmaps nas texturas de cor base

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0025](0025-base-color-texture.md).

## Contexto

Sem mipmaps, uma textura fina vista de longe cintila.

## Decisão

- A engine gera os níveis até 1×1 na carga, por média 2×2, no mesmo buffer de texturas.
- O shader escolhe o nível pelas derivadas da UV e interpola entre dois níveis.
- A média é feita nos bytes como estão, no mesmo espaço de cor do restante da engine. A conversão sRGB para linear continua fora.
- O limite de 32 MiB por cena segue contando só a imagem original; os níveis somam cerca de um terço na GPU, conferido pelo limite do dispositivo.

## Consequências

- De perto, a imagem não muda. De longe, muda: fica estável em vez de cintilar.
- Em dimensões ímpares, a média descarta a última linha ou coluna do nível.
- Uma cena no limite de texturas pode agora ser recusada por um dispositivo com limite de buffer menor que cerca de 43 MiB.

## Critério

Um xadrez de um texel visto de longe aparece cinza uniforme; a prova de cores exatas de perto não muda.
