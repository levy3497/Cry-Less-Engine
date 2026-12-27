# ADR 0064 — Shader de superfície do jogo

> **Estado da implementação:** Integrada.

## Contexto

Um só shader desenhava tudo: o agente não criava o visual que queria.

## Decisão

- O jogo escreve WGSL com `fn surface(at: Point, base: Surface) -> Surface` e, se quiser, `fn displace(at: Point) -> vec3f`. `Point` e `Surface` são o contrato; o resto do shader da engine não é.
- `World::load_surface` guarda o código por ordem de carga, como as imagens; o componente `Surfaced` leva o índice e quatro números.
- As funções entram no lugar de duas iguais de `render.wgsl`; a luz, a sombra e a névoa continuam da engine. A passada de sombra chama as duas.
- O código é conferido sem placa (naga); o que não compila é ignorado e `describe` avisa `bad_surface`.

## Consequências

Cada superfície é um desenho à parte, e a cena com alguma deixa de escolher o visível na placa. Não vale em `Terrain`, partículas nem `Beam`, e as sondas de luz não a veem.
