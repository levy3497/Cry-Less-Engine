# ADR 0006 — Malhas locais à cena

> **Estado da implementação:** Os limites fixos originais de objetos/malhas foram substituídos pelo orçamento do [0014](0014-scene-budget.md); formas prontas e modelos estão em [0040](0040-ready-shapes.md) e [0041](0041-reusable-models.md).

- **Estado** Aceita para a T5 inicial em 18/12/2026
- Complementa os ADRs [0004](0004-scene-state.md) e [0005](0005-local-session.md) sob a autoridade do [0002](0002-mvp-platform.md).

## Contexto

FR-03 pede importação e consulta por agentes. O primeiro caso é carregar uma pirâmide, desenhá-la duas vezes com transformações diferentes, consultar as referências, parar, reconstruir e descarregar. O operador continua controlando o sistema de arquivos.

## Decisão

Usar uma lista opcional de malhas por cena no esquema 1. Cada entrada tem ID e triângulos de posições XYZ. Omitir a referência preserva o cubo. O JSON usa o transporte e o validador existentes, sem resolver caminhos nem incorporar outro parser. A lista plana de faces repete vértices adjacentes, mas dispensa índices, atributos opcionais, conversão de eixos e dependências externas. OBJ exigiria escolher um subconjunto e tratar referências externas. glTF merece avaliação quando materiais ou intercâmbio justificarem o custo. Este formato serve apenas ao [contrato limitado](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md).

A validação é atômica. O runtime retém a geometria na CPU para reiniciar sem disco. Referências são contadas por ID da cena sob demanda. IDs diferentes não são comparados por conteúdo. Definições sem consumidores permanecem editáveis em lote e não ocupam espaço de geometria no buffer. A sessão libera a cena inteira fora da execução. O mesmo ID pode designar outra malha após liberação. Não há identificadores globais nem cache entre projetos.

O renderer empacota as posições referenciadas uma vez por execução e conserva a ordem dos objetos. Os desenhos compartilham faixas de um buffer e a textura do painel. A fila ordena escritas antes do desenho. O bind group mantém os recursos vivos. Ao parar, o descarte dos handles entrega ao wgpu o controle do trabalho em voo. Não há reciclagem manual de memória nem espera explícita por quadro. Preparação significa que o renderer enviou dados para uso, sem certificação de residência física.

## Reavaliação

Reavaliar quando o projeto exigir materiais próprios, importação de arquivos ou substituição individual de malhas em sessão. A recuperação automática do dispositivo não faz parte deste contrato.
