# Animação

**Estado:** proposta. A integração de animação não faz parte do runtime disponível.

## Necessidades pretendidas

O sistema poderá precisar de esqueletos, hierarquia de ossos, skinning, pesos, keyframes, curvas e interpolação, IK, blend trees, máquinas de estado, transições e sincronização com física.

A interface deve permitir que agentes descrevam e alterem animações em dados estruturados, sem editar manualmente grandes volumes de código.

## Validação

Combinar inspeção visual com verificações objetivas, incluindo:

- Deslizamento dos pés e contato com o chão.
- Penetração em geometria.
- Limites articulares e continuidade temporal.
- Transições abruptas e estados inconsistentes.
- Custo de avaliação por personagem e por frame.

## Tecnologias

Ozz-animation foi citada como referência a estudar, não como dependência escolhida. Formatos de importação, runtime próprio ou biblioteca e ferramentas de autoria continuam pendentes.
