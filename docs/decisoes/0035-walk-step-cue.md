# 0035 — Som de passo declarado pelo projeto

> **Estado da implementação:** Integrada. A referência de áudio por recurso permanece [0021](0021-audio-resources.md).

Estado: Aceita, 2026-12-22.

## Contexto

`walk.walk_audio` tocava um ambiente e um passo sintetizados para a rua.

## Decisão

`walk.step_cue` nomeia um cue de `audio_cues`. Ele toca a cada 30 ticks de movimento. Um nome não declarado retorna `invalid_audio`. O ambiente contínuo sai: o tocador de cues não repete em laço, e um laço só para isso ficaria para uma necessidade de projeto.

## Compatibilidade

`walk_audio` não é mais aceito. O projeto Street declara um `step.wav` sintetizado.

## Cobertura

Os testes de sessão conferem a sequência de cues em lotes de 1, 2 e 60 ticks, a ausência de cue e a recusa de um nome não declarado.
