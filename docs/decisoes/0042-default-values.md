# ADR 0042 — Valores padrão omitidos

> **Estado da implementação:** Integrada; preserve valores omitidos ao ler respostas e ao editar campos.

- **Estado original** Proposta em 22/12/2026
- Passo 3 do [ADR 0040](0040-ready-shapes.md).

## Contexto

Quase todo objeto repetia rotação zero e escala um, e quase todo acabamento repetia `cast` e `receive`.

## Decisão

`transform` e suas três partes, `cast` e `receive` passam a ter padrão. Ao escrever, a engine omite todo valor padrão, inclusive os do colisor. Na operação `transform` de `scene.edit`, um campo omitido mantém o valor atual, e não o padrão.

## Consequências

Cenas antigas continuam abrindo. Muda o contrato das respostas: `scene.state`, `scene.page` e `run.state` podem não trazer esses campos, e quem lê deve assumir o padrão. Salvar uma cena antiga a encurta. Câmera e luzes continuam explícitas.

## Critério

Abrir, salvar e reabrir dá o mesmo estado. Mover um objeto informando só `position` preserva escala e rotação.
