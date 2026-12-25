# ADR 0053 — Ajuste por instância de modelo

> **Estado da implementação:** Proposta junto do código; regras na [referência de cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#modelos-reusáveis).

- Estende o [ADR 0041](0041-reusable-models.md), que adiava os ajustes por instância.

## Contexto

Uma caixa fixa ou mais pesada entre várias iguais exigia outro modelo. O acabamento já podia ser trocado por `environment.assignments`; o colisor, não.

## Decisão

Um colisor em `physics.colliders` com o ID de um objeto com `model` substitui o colisor do modelo, por inteiro. Antes a cena era recusada por colisor repetido. A malha continua vindo só do modelo.

## Migração

Nenhum campo novo; cenas aceitas antes não mudam. Um binário anterior recusa a cena com o ajuste.

## Alternativas consideradas

- Misturar campo a campo: exigiria um segundo formato de colisor, todo opcional.
- Permitir `mesh` no objeto: outra forma é outro modelo.

## Critério

Ajustar uma instância não muda as outras, e o ajuste persiste ao salvar e reabrir.
