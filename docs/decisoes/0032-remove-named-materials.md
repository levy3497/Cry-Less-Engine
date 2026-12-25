# 0032 — Remover nomes de material de um jogo

> **Estado da implementação:** Integrada; a referência atual de materiais está em [cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#materiais-de-objeto).

Estado: Aceita, 2026-12-22. Substitui a compatibilidade de presets descrita em 0019.

## Contexto

`barrier`, `goal`, `asphalt`, `sidewalk` e `facade` eram aparências de dois jogos fixas no runtime.

## Decisão

Eles saem do formato. `material` aceita `panel`, `fur_shell` e `fur_cards`. Cor e padrão de um jogo ficam em `environment.palette` e `assignments`.

## Compatibilidade

Cenas com os nomes antigos são rejeitadas. Para migrar, crie uma definição na paleta e associe o objeto:

| Antigo | Definição |
| --- | --- |
| `barrier` | `{"rgb":[56,74,102],"cast":true,"receive":true}` |
| `goal` | `{"rgb":[5,125,26],"cast":false,"receive":false,"unlit":true}` |

O antigo `goal` tinha ainda uma moldura clara. Ela pode ser feita com a camada `edges`. Para a rua, o projeto [Street](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/examples/projects/street) já declara os três padrões na paleta.

## Cobertura

Os testes de pixel passaram a declarar esses acabamentos na paleta, com os mesmos limites de cor.
