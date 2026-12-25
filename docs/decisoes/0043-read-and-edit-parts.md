# ADR 0043 — Ler e editar um pedaço

> **Estado da implementação:** Integrada; a interface vigente está no [guia MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

- **Estado original** Proposta em 22/12/2026
- Passo 4 do [ADR 0040](0040-ready-shapes.md). Estende o [ADR 0009](0009-scene-revision.md).

## Contexto

`scene.page` já lia objetos sem geometria, mas só por posição na lista. `scene.edit` devolvia a cena inteira: mover um objeto em `reach` custava cerca de 4,7 KB na resposta.

## Decisão

- `scene.page` aceita `ids` (1 a 128) em vez de `offset` e `limit`. Devolve só `revision`, `scene_id` e os objetos, na ordem pedida. ID inexistente retorna `not_found` com `object_id`.
- `scene.edit` devolve `project_id`, `scene_id`, `revision`, `changed` (objetos adicionados ou transformados, na forma curta), `removed` (IDs) e `camera` quando a câmera muda. Não devolve `state`, `assets`, `status` nem os campos `paged`.
- Números dos objetos saem como foram escritos (`0.1`, e não a conversão para 64 bits).

## Migração

Quem lia `data.state` de `scene.edit` usa `changed` e `removed`, ou chama `scene.state`. `scene.state`, `scene.create` e a CLI `scene --stdin` não mudam. Consumidores no repositório (testes de sessão e MCP) foram ajustados.

## Alternativas consideradas

- Campo para pedir a resposta curta: mantém o contrato, mas o agente gasta mais por padrão. O motor é alfa.
- Nova operação `object.get`: mais uma ferramenta no contexto do agente.

## Medição

Em `reach`, pela sessão JSON: ler um objeto devolve 204 bytes e movê-lo devolve 237. Antes, `scene.edit` devolvia a cena, como `scene.state` (4 697 bytes).

## Critério

Mover um objeto com `scene.page` por ID e `scene.edit`, sem `scene.state`, com resposta que não cresce com a cena.
