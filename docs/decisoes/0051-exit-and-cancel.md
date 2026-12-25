# ADR 0051 — Saída de sensor e cancelamento de temporizador

> **Estado da implementação:** Proposta junto do código; regras na [referência de cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- Estende o [ADR 0049](0049-game-logic.md).

## Contexto

Uma placa não "soltava": o gatilho só agia na entrada. E um temporizador agendado não podia ser desarmado.

## Decisão

- O gatilho ganha `exit`, ação rodada quando um dos objetos de `by` (ou o ator) sai do sensor. Um gatilho pode ter só `exit`.
- A ação ganha `cancel`, o nome da ação cujo temporizador é descartado, antes do próprio `after`.
- Entradas e saídas seguem a ordem da física no tick, antes dos temporizadores.
- `exit` é por objeto, como a entrada. Remover o objeto ou o sensor não é uma saída.

## Migração

Campos opcionais; cenas atuais não mudam. A ação de saída registra o mesmo evento `trigger_action`. Um binário anterior recusa cenas com os campos novos.

## Alternativas consideradas

- Gatilho separado com `on: "exit"`: repetiria o par sensor e objeto, hoje único.
- Disparar `exit` só quando o sensor esvazia: assimétrico com a entrada; um contador resolve.

## Critério

Atravessar a placa arma e desarma o temporizador, em lotes de 1, 2 e 60 ticks. Sem `exit`, o temporizador dispara. Nome inexistente é recusado.
