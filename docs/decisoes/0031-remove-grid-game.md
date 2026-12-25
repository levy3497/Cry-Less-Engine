# 0031 — Remover o jogo de grade embutido

> **Estado da implementação:** Integrada; substitui somente as partes descritas dos ADRs anteriores.

Estado: Aceita, 2026-12-22. Substitui a parte de grade de 0018 e 0023.

## Contexto

A engine nasceu para um jogo. As regras dele, o nome, o som de vitória, o losango do jogador e a borda da arena continuavam no runtime e no formato de cena.

## Decisão

Sai tudo o que era só desse jogo. Um jogo é um projeto com `physics`, `program` e dados.

## Compatibilidade

Quebra o contrato:

- `state.rules` não é mais aceito na cena.
- `cryless game replay` não existe. `cryless game play` exige `--project`.
- O MCP não descreve mais `rules`.
- Sai o evento `grid_contact`.

Para migrar uma cena com `rules`: declare `physics` para o movimento e os bloqueios, um sensor para a meta e `program` para a vitória, como no exemplo [Reach](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/reach/README.md).

## Cobertura

O replay externo e o ensaio de redimensionamento do jogo saíram. A rodada com janela agora usa o Reach, no teste de sessão e no `tools/mcp/test.mjs --live`. O determinismo sem janela segue coberto por `game auto`.
