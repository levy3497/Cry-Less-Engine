# 0027 — Snapshot salvo como cena inicial

> **Estado da implementação:** Integrada. O contrato de startup foi ampliado pela troca de cena em [0046](0046-scene-change.md).

Estado original: Proposta, 2026-12-22. Comportamento aprovado pelo mantenedor. Complementa 0015.

## Contexto

`scene.save` publica `scene-<revisao>.json` e conserva o ID da cena. A abertura exigia que `startup.snapshot` fosse igual a esse ID, entao o arquivo salvo nao servia como cena inicial sem copiar sobre outro.

## Decisao

`startup.snapshot` nomeia o arquivo. O ID da cena vem do conteudo e pode ser outro. `project.open` devolve o ID em `scenes`, e `startup.walk` se aplica a essa cena.

## Compatibilidade

Projetos existentes usam nomes iguais e nao mudam. Projetos com nomes diferentes, antes recusados com `invalid_project`, passam a abrir. Versoes anteriores continuam recusando.

## Alternativas consideradas

Um comando que publica o salvamento como cena inicial teria de sobrescrever o manifesto ou a cena, contra a garantia de nao sobrescrever do salvamento. Mudar o nome do arquivo salvo quebraria consumidores de `scene.save`.

## Limites

Trocar a cena inicial continua sendo uma edicao do manifesto.
