# 0026 — Marcacoes no tempo e camera interpolada

> **Estado da implementação:** Integrada. A lógica de cenas e gatilhos foi estendida em [0046](0046-scene-change.md) e [0049](0049-game-logic.md).

Estado original: Proposta, 2026-12-22. Formato aprovado pelo mantenedor. Complementa 0018 e 0022.

## Contexto

O programa so mudava quando alguem enviava uma acao ou apertava uma tecla, e a camera sempre cortava. Uma cena dirigida precisa trocar de plano sozinha, igual com e sem janela.

## Decisao

`program.timeline` e uma lista de `{tick, action}` que o relogio de 60Hz dispara. `actions.<id>.camera_blend` leva a camera ate `camera` em 1 a 3600 ticks.

- Ticks estritamente crescentes, a partir de 1, no maximo 256, nunca depois de `duration`. Ha uma marcacao, portanto uma camera, por tick.
- A marcacao usa uma acao declarada, com todos os seus efeitos. `requires` nao satisfeito pula a marcacao.
- No mesmo tick, a entrada do usuario vale primeiro e a marcacao depois.
- O historico publica `timeline_action`, sem fabricar `input_action`.
- A interpolacao de posicao, alvo e campo de visao e linear e parte da pose mostrada, mesmo no meio de outra. No tick da marcacao a pose ainda e a anterior; no tick + `camera_blend`, a de destino. Uma pose intermediaria invalida para o renderizador nao e mostrada: fica a anterior.
- Sem `camera_blend` o corte e seco, como antes. Reset volta a camera inicial.

## Compatibilidade

Os dois campos sao opcionais e omitidos quando vazios: cenas existentes nao mudam. Versoes anteriores recusam uma cena que os use. Leitores de `game.events` passam a poder receber o tipo `timeline_action`.

## Alternativas consideradas

Uma trilha propria de quadros-chave de camera separaria a camera das acoes e nao dispararia material, cue ou outcome. Curvas e suavizacao ficam para quando uma cena precisar.

## Limites

Nao ha curvas, orbita, movimento de atores pela agenda nem repeticao da lista.
