# ADR 0049 — Gatilhos por objeto, condições e temporizador

> **Estado da implementação:** Integrada; saída de sensor e cancelamento vêm no [0051](0051-exit-and-cancel.md); as regras de gatilho, condições e temporizador estão na [referência de cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#gatilhos-condições-e-temporizador).

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0016](0016-simulation-events.md) e o [ADR 0026](0026-timeline-camera.md).

## Contexto

Só o ator disparava gatilhos: uma caixa não acionava uma placa e um inimigo não interagia com objetos. Contadores só tinham “pelo menos”, sem senão, e nada acontecia um tempo depois de um evento.

## Decisão

- O gatilho ganha `by`, a lista dos objetos que o disparam. Omitido, vale o ator, como antes.
- O registro `sensor_enter`/`sensor_exit` desses objetos usa `entity` para quem entrou. Só os pares citados em `by` são conferidos, na posição de cada tick e no trajeto reto desde o anterior.
- A ação ganha `equals`, `below`, `otherwise` (ação alternativa, sem ciclos) e `after: [ticks, ação]`.
- Um temporizador por ação agendada; pedir de novo reinicia. A contagem usa o passo fixo e é zerada ao reiniciar.

## Migração

Cenas antigas não mudam. Passam a existir o evento `timer_action` e a chave `timers` no relatório, só em quem usa `after`. Quem lê `sensor_enter` não deve presumir que `entity` é o ator.

## Alternativas consideradas

- Todo objeto dispara todo gatilho: mudaria as cenas atuais, e o chão ou uma parede entrariam nos sensores.
- Blocos `if`/`else` com lista de ações: mais expressivo, mas é uma linguagem. Fica para o script.
- Temporizadores acumulados: a fila cresceria sem limite com eventos repetidos.

## Consequências

O trajeto reto pode errar a curva de uma patrulha muito rápida. Não há ação na saída do sensor (a placa não “solta”), nem condição “maior que” separada (`at_least` com valor mais um), nem “ou” entre condições, nem cancelamento de temporizador.

## Critério

Uma caixa empurrada e uma patrulha acionam um sensor que o ator não toca; sem `by`, nada acontece. Contador escolhe entre a ação e o `otherwise`; a ação agendada não roda um tick antes. Testes em `src/simulation/systems.rs`.
