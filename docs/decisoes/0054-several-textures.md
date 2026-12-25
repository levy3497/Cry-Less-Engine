# ADR 0054 — Várias texturas de cor base por GLB

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0025](0025-base-color-texture.md).

## Contexto

Um modelo com dois materiais texturizados era recusado, embora o renderizador já aceitasse várias texturas por cena.

## Decisão

- Um GLB aceita até 8 texturas PNG embutidas. Cada material usa a sua em `baseColorTexture`.
- Os pixels de um modelo somam no máximo 4 MiB, o mesmo que a imagem única de 1024×1024. Combustível, memória e saída do worker não mudam.
- Cada entrada de `textures` é decodificada, mesmo sem uso, e conta no limite.
- No resumo de importação, `texture` continua com o tamanho da primeira.

## Migração

Modelos aceitos antes não mudam. Um binário anterior recusa modelos com mais de uma textura.

## Alternativas consideradas

- Teto de pixels maior: exigiria rever memória e combustível do worker sem um caso de prova.

## Critério

Cada primitiva recebe a textura do seu material. Excesso de quantidade ou de pixels e referência fora da lista são recusados.
