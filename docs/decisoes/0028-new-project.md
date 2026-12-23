# 0028 — Criacao de projeto

> **Estado da implementação:** Integrada. Consulte o [guia curto](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/guias/agentes.md) para o formato de criação atual.

Estado original: Proposta, 2026-12-22. Comando aprovado pelo mantenedor.

## Contexto

Comecar um projeto exigia copiar um exemplo e remover o que nao servia.

## Decisao

`cryless project new DIR` grava `cryless.json` e `scene-main.json` a partir de um modelo embutido no executavel: chao, um bloco, um ator com fisica e duas cameras em E e Q. O diretorio precisa nao existir ou estar vazio; nada e sobrescrito. O ID vem do nome do diretorio quando ja e valido, ou `my-game`.

## Alternativas consideradas

Um modelo em `examples/` exigiria o repositorio ao lado do executavel. Uma cena vazia nao abre em `game play`.

## Limites

Ha um unico modelo. Uma falha de escrita no segundo arquivo deixa o primeiro, e o comando recusa repetir no mesmo diretorio.
