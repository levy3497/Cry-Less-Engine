# ADR 0057 — Iluminação em espaço linear, opcional por cena

> **Estado da implementação:** Proposta junto do código; opção por cena escolhida pelo mantenedor.

- Estende o [ADR 0025](0025-base-color-texture.md), o [ADR 0037](0037-ambient-and-point-lights.md) e o [ADR 0055](0055-mipmaps.md).

## Contexto

Os bytes sRGB de texturas e cores chegam sem conversão ao alvo Unorm. Filtro, mipmaps e luz fazem contas sobre valores codificados. Luzes somadas saturam cedo, o meio-tom do difuso fica escuro e texturas de alto contraste escurecem à distância. A referência de cenas já chama `sun.color` de RGB linear, mas a conta não é linear. O glTF define `baseColorFactor` e cores de vértice como lineares; hoje são lidos como sRGB.

## Proposta

A cena ganha o campo opcional `color_space`, com `"srgb"` (padrão, o comportamento atual) ou `"linear"`.

Em `"linear"`:

- Texturas, paleta, acabamentos, painel embutido e o cinza e o piso padrão são decodificados de sRGB antes da conta. O alpha não muda.
- Fator de cor e cor de vértice do GLB, `sun.color`, `ambient` e a cor das luzes já são lineares e entram como estão.
- A filtragem bilinear e a mistura entre mipmaps usam valores lineares. Os níveis são calculados em linear e guardados em sRGB de 8 bits.
- A cor final é codificada em sRGB no shader. O alvo continua `Unorm`; o texto na tela não muda.

Não há tone mapping: valores acima de 1 continuam cortados (assunto da M24).

## Impacto e migração

Cenas existentes não mudam nenhum pixel. Quem ativar `"linear"` verá meios-tons mais claros e precisa rever `ambient`, `intensity` e as cores de luz; os valores padrão de ambiente e sol foram ajustados à conta antiga. Um binário anterior recusa o campo. O esquema JSON e a referência de cenas ganham o campo.

## Alternativas consideradas

- **Linear para todas as cenas:** um só caminho, mas muda a aparência de todo projeto e exige recalibrar os exemplos.
- **Linear só nos mipmaps:** corrige o escurecimento à distância e deixa a luz como está; também muda cenas existentes.
- **Alvo `UnormSrgb`:** a conversão sairia de graça, mas a superfície de janela nem sempre o oferece, e o texto e a captura teriam de mudar.
- **Manter sRGB:** sem custo, e bloqueia a M16 e a M24.

## Critério

Em GPU: sem o campo, as capturas atuais são idênticas byte a byte; com `"linear"`, um plano sob meia luz mostra o valor esperado da conversão, e um xadrez preto e branco à distância converge para o cinza de 50% de luz (188), não 128 como em `srgb`. Valor desconhecido é recusado.
