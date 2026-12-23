# ADR 0044 — Contadores e condições

> **Estado da implementação:** Integrada; condições e gatilhos ganharam extensões no [0049](0049-game-logic.md).

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0018](0018-composed-simulation.md).

## Contexto

`signal` e `requires` só dizem ligado ou desligado. Não dava para escrever "a porta abre com três chaves". Gatilho de física só ligava sinal, então andar até uma chave não executava nada.

## Decisão

- `program.counters`: até 16 nomes com o valor inicial, de 0 a 1 000 000. Cada rodada começa nesses valores.
- Ação `add: ["keys", 1]` soma (aceita negativo; o contador fica entre 0 e 1 000 000).
- Ação `at_least: ["keys", 3]` só roda se o contador chegou ao valor. Vale junto com `requires`.
- Gatilho de física nomeia `signal` **ou** `action`. A ação roda quando o ator entra no sensor, se as condições valem. O evento é `trigger_action`.
- Em `texts`, `{keys}` mostra o valor do contador.
- O relatório do jogo traz `counters` quando o programa declara algum.

Na ordem de um passo: entrada do jogador, gatilhos, marcações de tempo.

## Alternativas consideradas

- `if` e expressões em JSON: viram uma linguagem sem ferramentas. Script isolado fica para outro ADR.
- Sensores que contam sozinhos: resolve só o caso das chaves.

## Consequências

- Projetos antigos não mudam. Gatilho com `signal` continua igual.
- O gatilho repete a cada nova entrada. Para pegar uma vez, o objeto precisa sair do jogo (próximo ADR) ou a ação precisa de uma condição.

## Critério

A porta abre com três chaves e não abre com duas; reiniciar zera; a mesma sequência repete o mesmo histórico.
