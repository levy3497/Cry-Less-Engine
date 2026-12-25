# 0037 — Luz ambiente e luzes pontuais

> **Estado da implementação:** Integrada: ambiente e até quatro luzes pontuais sem sombra.

Estado original: Proposta, 2026-12-22.

## Contexto

Uma cena tinha só um sol e uma luz ambiente fixa em 0,18.

## Decisão

- `state.ambient` é RGB de 0 a 1 no lugar do 0,18.
- `state.lights` tem até 4 luzes pontuais com `position`, `color`, `intensity` de 0 a 100 e `range` até 1000. A força cai até zero em `range`.
- Sombra continua só no sol.
- O piso escala com o ambiente em relação a 0,18 e recebe as luzes.
- Cenas sem esses campos usam os mesmos valores de antes. Uma cena sem sol que declara um deles troca o sombreamento de estúdio pela iluminação declarada.

## Custo

O buffer de cena ganha 144 bytes e o fragmento percorre no máximo 4 luzes. O passo de instância passa a vir da contagem de objetos, não do tamanho do buffer.

## Alternativas

Luzes direcionais extras não fazem um poste ou uma lâmpada. Um número livre de luzes pede recorte por região e não tem caso que o justifique agora.
