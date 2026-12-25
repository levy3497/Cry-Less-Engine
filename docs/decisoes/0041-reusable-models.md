# ADR 0041 — Modelos reusáveis

> **Estado da implementação:** Integrada; modelos reusáveis não constituem subcenas com hierarquia e ajustes arbitrários.

- **Estado original** Proposta em 22/12/2026
- Passo 2 do [ADR 0040](0040-ready-shapes.md). Estende o [ADR 0039](0039-dynamic-bodies.md).

## Contexto

Três caixas iguais repetiam o colisor e o acabamento em três lugares da cena. Um agente escrevia e conferia cada cópia.

## Decisão

Um mapa `state.models` define `mesh`, `finish` e `collider`, todos opcionais. O objeto usa `"model":"nome"`. Na leitura, a engine preenche a malha, a atribuição de acabamento e o corpo físico de cada instância. Ao escrever (salvar, `scene.state`, `scene.page`), remove o que preencheu. Adicionar ou remover um objeto refaz as partes derivadas.

`physics.colliders` passa a ser opcional e lista só o que os modelos não dão. Um objeto com modelo e colisor próprio ao mesmo tempo era recusado por colisor repetido; o [ADR 0053](0053-instance-overrides.md) mudou isso.

## Alternativas consideradas

- Resolver o modelo em cada consumidor: renderer, física, descrição e ações teriam de conhecer modelos.
- Permitir ajustes por instância: adiado aqui; o colisor passou a ser ajustável no [ADR 0053](0053-instance-overrides.md).

## Consequências

Cenas sem `models` não mudam. Um binário antigo recusa cenas com modelos. O actor continua com colisor explícito, pois o modelo não aceita `kinematic` pelo MCP e o motor exige um só actor.

## Critério

Três objetos de uma definição têm três corpos. Modelo, malha ou acabamento inexistente é recusado com o campo. Salvar mantém a forma curta.
