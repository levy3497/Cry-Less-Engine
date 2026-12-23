# ADR 0045 — Criar e remover objetos no jogo

> **Estado da implementação:** Integrada; criação e remoção referem-se a entidades predeclaradas na cena.

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0044](0044-counters-and-conditions.md).

## Contexto

Uma chave pega precisa sumir e voltar no reinício. Uma porta precisa sair do caminho.

## Decisão

- Ação `remove: ["id"]` tira objetos do jogo: não desenha, não colide, não sente. `create: ["id"]` devolve. Corpo dinâmico volta no lugar declarado, parado.
- `program.absent` lista os objetos que começam fora.
- Só objetos declarados em `objects`. O ator nunca sai. Até 64 por lista.
- Reiniciar volta ao estado declarado. `run.describe` não lista o que está fora; o relatório traz `absent`.
- A física aplica a mudança no passo seguinte ao da ação.

## Alternativas consideradas

- Instanciar modelos em tempo de execução: sem limite conhecido para desenho, física e replay. Declarar o objeto e criá-lo depois cobre chaves, portas e inimigos.
- Mover para longe com `move_to`: não vale para objetos com colisor.

## Consequências

- Objetos fora continuam contando no orçamento e nos 32 colisores.
- Um objeto criado em cima do ator ou de uma caixa é empurrado pela física, sem recusa.
- Projetos antigos não mudam.

## Critério

A chave some ao ser pega e volta no reinício; a parede removida deixa passar e a criada volta a barrar.
