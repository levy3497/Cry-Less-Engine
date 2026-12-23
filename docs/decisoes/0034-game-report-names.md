# 0034 — Nomes neutros no estado da partida

> **Estado da implementação:** Integrada. O ID da cena e o estado são contratos atuais; troca de cena muda a rodada conforme [0046](0046-scene-change.md).

Estado: Aceita, 2026-12-22.

## Decisão

- `status: "em_jogo"` passa a `"playing"`.
- `game_id` passa a ser o ID da cena, no lugar de `walk` ou `kinematic`, e aparece em toda resposta de partida.
- O fim de rodada continua em `outcome`, já em inglês.

## Compatibilidade

Quem comparava `em_jogo`, `walk` ou `kinematic` troca pelos valores novos.

## Cobertura

Os testes de sessão conferem os dois campos no movimento simples e no movimento com física.
