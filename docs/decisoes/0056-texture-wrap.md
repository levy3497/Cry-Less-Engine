# ADR 0056 — Modos de borda das texturas

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0025](0025-base-color-texture.md).

## Contexto

Arte exportada com borda fixa ou espelhada era recusada.

## Decisão

- O `sampler` do GLB pode pedir repetir, fixar na borda ou espelhar, por eixo.
- O modo vale por textura. Filtros do `sampler` continuam ignorados.
- Outro valor de borda, ou um `sampler` inexistente, recusa o modelo.

## Migração

Modelos aceitos antes não mudam. Um binário anterior recusa os modos novos.

## Critério

Com a UV deslocada em um ladrilho, cada modo mostra as cores esperadas na prova em GPU.
