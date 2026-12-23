# ADR 0060 — Recorte por alpha em materiais GLB

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0025](0025-base-color-texture.md).

## Contexto

Folhas, grades e cartões de pelo ou cabelo são feitos com recorte pelo alpha da textura. Qualquer `alphaMode` diferente de `OPAQUE` era recusado.

## Decisão

- Um material GLB aceita `alphaMode: "MASK"`. O texel com alpha abaixo de `alphaCutoff` (padrão 0,5, entre 0 e 1) não é desenhado, nem na cor nem na sombra. O alpha é filtrado como a cor.
- `MASK` exige `baseColorTexture`, alpha 1 em `baseColorFactor` e nas cores de vértice. Sem textura o recorte seria tudo ou nada.
- `BLEND` continua recusado: pede ordenação e outra regra de sombra, sem caso de prova.
- Normal, metallic-roughness, oclusão e emissão continuam recusados: a iluminação ainda não os usa.
- Camadas de pelo (`fur_shell`, `fur_cards`) sobre a mesma malha não herdam o recorte.

## Migração

Cenas existentes não mudam: materiais opacos ignoram o alpha e `MASK` era recusado. Um binário anterior recusa o modelo.

## Limite conhecido

Os mipmaps fazem a média do alpha, e um recorte fino encolhe à distância. Corrigir com preservação de cobertura se uma cena mostrar o problema.

## Critério

Em GPU: um texel logo abaixo do limite não deixa pixel nem sombra; no limite, o quadro é igual ao opaco; um material opaco com alpha zero continua desenhado. Valores fora da faixa e materiais sem textura são recusados.
