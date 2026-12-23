# ADR 0047 — Câmera que segue o ator

> **Estado da implementação:** Integrada; câmera de acompanhamento é opt-in.

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0026](0026-timeline-camera.md).

## Contexto

A câmera só mudava por ação. Numa fase maior que o quadro, o ator sumia.

## Decisão

`physics.camera_follow: true` soma à câmera o deslocamento do ator desde o início da rodada, em posição e alvo. O enquadramento é o que a cena declarou. Com ações de câmera, a pose da ação recebe o mesmo deslocamento. Se o resultado passar dos limites da câmera, ela fica na última pose.

## Alternativas consideradas

- Distância e altura próprias: repetiria o que `camera` já diz.
- Zona morta e suavização: podem vir depois, com outro campo. Hoje o ator fica sempre no mesmo lugar da tela.

## Consequências

- Poses de ações de câmera são relativas ao início do ator enquanto ele é seguido.
- Projetos antigos não mudam.

## Critério

O ator não sai do lugar na tela ao andar; reiniciar volta à câmera declarada.
