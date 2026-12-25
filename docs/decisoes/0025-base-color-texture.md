# 0025 — Textura de cor base em GLB

> **Estado da implementação:** Integrada no subconjunto de PNG e GLB descrito; o limite é de formato e orçamento do importador, não uma meta de desempenho.

- **Estado original:** Proposta
- **Data:** 2026-12-22

## Contexto e problema

Arte exportada de ferramentas comuns era recusada: o importador não aceitava imagens, texturas nem `doubleSided`.

## Decisão

- (Limite de um por modelo ampliado pelo [0054](0054-several-textures.md).) Um GLB pode ter um PNG embutido, de 8 bits por canal e até 1024×1024, usado como `baseColorTexture` com `TEXCOORD_0`. A repetição é o único modo de borda (os demais vieram no [0056](0056-texture-wrap.md)); a amostragem é bilinear, sem mipmaps (mipmaps acrescentados pelo [0055](0055-mipmaps.md)).
- A decodificação fica no worker isolado, com o crate `png`. A saída passa a ser o JSON, um byte zero e os pixels RGBA8.
- Os bytes sRGB chegam sem conversão ao alvo Unorm. O fator de cor e a luz multiplicam esses valores, no mesmo espaço das outras cores da engine. O canal alpha é ignorado (recorte opcional no [0060](0060-alpha-cutout.md)).
- `doubleSided` duplica a primitiva com a face invertida. Ela conta em dobro nos orçamentos de faces; o limite de 32.768 faces únicas por modelo vale sobre o resultado.
- Recusas previsíveis informam o motivo em `error.cause`, com o código `invalid_asset`.
- As texturas de uma cena somam no máximo 32 MiB, em um único buffer lido pelo shader.

## Limites medidos

| Limite | Antes | Depois |
| --- | --- | --- |
| Saída do worker | 4 MiB de JSON | 4 MiB de JSON e 4 MiB de pixels |
| Combustível | 200 milhões | 700 milhões |
| Memória do worker | 96 MiB | 96 MiB |
| Prazo | 8 s | 8 s |

O teto do interpretador foi ampliado para aceitar PNG RGBA8 dentro dos limites. PNG de 16 bits é recusado. O perfil `dev` otimiza `wasmi` para manter a decodificação dentro do prazo. Medições locais ficam fora do repositório.

## Alternativas consideradas

- **`zune-png`:** também puro Rust e permissivo. O `png`, do projeto image-rs, tem manutenção mais ampla. O módulo WASM foi de 154 KB para 275 KB.
- **Decodificar no processo principal:** rejeitada, o conteúdo não é confiável.
- **Uma textura de GPU por material:** exigiria um bind group por desenho. O buffer único mantém o pipeline atual.
- **Ignorar `doubleSided`:** aceitaria o arquivo com o verso invisível.

## Consequências

- JPEG, várias texturas, normal map, metallic-roughness, oclusão, emissão, alpha, câmeras e extensões continuam fora.
- Sem mipmaps, texturas distantes podem cintilar.
- Camadas de pelo usam só o fator de cor.
- Uma paleta local atribuída ao objeto continua substituindo a textura.

## Critério para reavaliar

Arte que precise de JPEG, de mais de uma textura por modelo ou de imagem maior.
