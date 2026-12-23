# ADR 0040 — Formato curto: formas prontas

> **Estado da implementação:** Integrada; segue-se a reutilização de modelos e defaults nos ADRs [0041](0041-reusable-models.md) e [0042](0042-default-values.md).

- **Estado original** Proposta em 22/12/2026
- Estende o [ADR 0006](0006-scene-meshes.md).

## Contexto

Um agente paga tokens por cada byte que escreve ou lê. Em `reach`, a cena tinha 33 227 bytes, quase tudo triângulos de caixas. `crates` tinha 3 561 bytes e usa o cubo padrão. `scene.page` já lê objetos sem geometria e `scene.edit` já move um objeto, mas `scene.state` devolve a cena inteira.

## Decisão

O formato curto chega em três passos, cada um em um PR:

1. **Formas prontas.** Uma entrada de `meshes` pode trocar `triangles` por `box`, `plane` ou `sphere`.
2. **Modelos reusáveis.** Desenho e colisor numa definição, várias instâncias.
3. **Valores padrão omitidos.**

Este ADR fixa o passo 1:

```jsonl
{"id":"wall","box":[8.4,0.4,0.2]}
{"id":"ground","plane":[8,6],"center":[0,0.1,0]}
{"id":"ball","sphere":0.5,"segments":16}
```

- `box`: largura, altura e profundidade. `plane`: largura e profundidade, virado para +Y, uma face só. `sphere`: raio.
- `center` é opcional e vale origem. `segments` só vale em `sphere`: 3 a 64, padrão 16.
- Tamanhos ficam acima de 0 até 2000. Os vértices continuam dentro de ±1000.
- A engine gera os triângulos na leitura. Renderer, física, orçamento e `scene.page` não mudam.
- Salvar e `scene.state` devolvem a forma curta. `scene.batch` com `extend` sobre uma forma a converte em triângulos explícitos.
- Cenas com `triangles` continuam abrindo. Não há mudança de `schema`. Um binário antigo recusa uma cena com formas.

## Alternativas consideradas

- Forma direto no objeto: evita um ID, mas duplica a definição em cada instância e antecipa o passo 2.
- Gerar os triângulos numa ferramenta externa: o arquivo continuaria longo.

## Consequências

Cenas menores e legíveis. A lista de formas é fechada: outra forma exige mudar o motor. A esfera tem textura simples por face, como qualquer malha explícita.

## Medição

Depois do passo 1, `reach` tem 10 511 bytes (antes 33 227). Em JSON compacto, o estado passou de cerca de 7,5 KB para 4 KB, e as malhas de 3 855 para 359 bytes. Para mover um objeto, `scene.page` devolve os objetos (cerca de 900 bytes em `reach`) e `scene.edit` recebe o `transform` completo. Ler a cena toda com `scene.state` ainda custa o estado inteiro; o passo 4 do plano trata disso.

## Critério

`reach` reescrito tem a mesma imagem e menos de um terço dos bytes. Forma desconhecida, tamanho zero ou negativo e excesso de triângulos são recusados.
