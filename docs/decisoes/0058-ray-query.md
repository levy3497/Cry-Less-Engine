# ADR 0058 — Consulta de raio

> **Estado da implementação:** Proposta junto do código.

- Estende o [ADR 0017](0017-entity-colliders.md).

## Contexto

Um agente não sabe se há parede entre dois pontos sem andar até lá. A projeção de `run.describe` ignora oclusão e não é física.

## Decisão

- `game.ray` recebe `run_id`, `from`, `to` e `ignore` opcional e devolve o primeiro colisor sólido do segmento (`entity`, `distance_m`, `point_m`) ou `null`, com o `step` consultado.
- Sensores, corpos desativados e objetos ausentes não bloqueiam. Um segmento que começa dentro de um corpo o atinge em 0.
- `radius_m` opcional, de 0,01 a 10, varre uma esfera: serve para saber se um corpo passa. `distance_m` e `point_m` passam a ser os do centro da esfera no contato.
- Só leitura: não avança o tempo nem gera evento. Os filtros `group` e `mask` não se aplicam.
- Pontos a até 1000 m da origem e diferentes entre si; cena sem `physics` responde `no_physics`.

## Migração

Operação nova. Nenhum contrato existente muda. Um binário anterior a recusa como pedido inválido.

## Alternativas consideradas

- Raio dentro de um programa (condição de linha de visão): mais uma regra declarativa, sem caso que a peça ainda.
- Devolver todos os corpos atingidos ou normal da face: sem consumidor.
- Varredura de caixa ou cápsula: a esfera cobre a pergunta de passagem.

## Critério

Atravessa o sensor, para na parede, passa a atingir o corpo de trás quando a parede some, sem mudar o passo.
