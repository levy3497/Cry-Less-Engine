# 0033 — Aparência padrão neutra

> **Estado da implementação:** Integrada; os defaults atuais também incluem a serialização compacta do [0042](0042-default-values.md).

Estado: Aceita, 2026-12-22.

## Contexto

Objeto sem material aparecia como um painel laranja, o piso e o fundo eram azuis e o título da janela trazia um texto de um jogo.

## Decisão

- Objeto sem `material` nem cor de asset é cinza liso.
- `"material": "panel"` mantém o painel texturizado.
- Piso e fundo são cinza.
- O título traz o nome do projeto e o resultado.

## Compatibilidade

As cenas continuam válidas e mudam de aparência. Para o visual anterior do objeto, declare `"material": "panel"`. A cena `orbit` embutida e os exemplos `pair` e `pyramids` passaram a declarar.

## Cobertura

O teste de pixel confere o cinza do objeto sem material, o laranja do painel e o fundo com canais iguais.
