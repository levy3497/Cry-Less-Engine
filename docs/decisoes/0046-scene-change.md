# ADR 0046 — Trocar de cena

> **Estado da implementação:** Integrada; o projeto Keys prova as duas fases e o pacote inclui destinos alcançáveis.

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0015](0015-project-runtime.md) e o [ADR 0044](0044-counters-and-conditions.md).

## Contexto

Um projeto abria só a cena de `startup`. Não havia segunda fase nem menu.

## Decisão

- Ação `scene: "level2"` encerra a rodada e inicia `scene-level2.json` do mesmo projeto.
- Ao carregar uma cena, cada destino precisa ter o arquivo. O resto é conferido na troca; um erro aparece nela e a partida continua na cena atual, sem a troca pendente.
- A nova cena começa do zero: contadores, objetos e posições. O progresso salvo passa adiante. `round_id` sobe e o histórico recomeça com `scene_change`.
- Reiniciar recomeça a cena atual.
- A cena autorada da sessão não muda: `scene.save` e `scene.edit` continuam nela.
- O pacote inclui as cenas alcançáveis a partir da inicial.
- Na janela, a troca recria o renderizador na mesma janela. `game auto` para se a nova cena não tem `duration`.

## Alternativas consideradas

- Várias fases num arquivo só: estoura os limites de 32 colisores e do orçamento.
- Lista de cenas no `cryless.json`: mais um lugar para manter; o destino na ação já diz o que é alcançável.

## Consequências

- Recriar o renderizador pode dar uma pausa curta na troca.
- `walk` do `startup` não vale nas outras cenas: elas usam `program` ou `physics`.
- Projetos antigos não mudam.

## Critério

Terminar a fase 1 abre a 2; a mesma sequência repete o mesmo histórico.
