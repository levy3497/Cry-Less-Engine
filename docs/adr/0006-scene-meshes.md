# ADR 0006 — Malhas locais à cena

- **Estado** Aceita para a T5 inicial em 18/12/2026
- Complementa os ADRs [0004](0004-scene-state.md) e [0005](0005-local-session.md) sob a autoridade do [0002](0002-mvp-platform.md).

## Contexto

FR-03 pede importação e consulta por agentes. O primeiro caso é carregar uma pirâmide, desenhá-la duas vezes com transformações diferentes, consultar as referências, parar, reconstruir e descarregar. O operador continua controlando o sistema de arquivos.

## Decisão

Usar uma lista opcional de malhas por cena no esquema 1. Cada entrada tem ID e triângulos de posições XYZ. Omitir a referência preserva o cubo. O JSON usa o transporte e o validador existentes, sem resolver caminhos nem incorporar outro parser. A lista plana de faces repete vértices adjacentes, mas dispensa índices, atributos opcionais, conversão de eixos e dependências externas. OBJ exigiria escolher um subconjunto e tratar referências externas. glTF merece avaliação quando materiais ou intercâmbio justificarem o custo. Este formato serve apenas ao [contrato limitado](../SCENES.md).

A validação é atômica. O runtime retém a geometria na CPU para reiniciar sem disco. Referências são contadas por ID da cena sob demanda. IDs diferentes não são comparados por conteúdo. Definições sem consumidores permanecem editáveis em lote e não ocupam espaço de geometria no buffer. A sessão libera a cena inteira fora da execução. O mesmo ID pode designar outra malha após liberação. Não há identificadores globais nem cache entre projetos.

O renderer empacota as posições referenciadas uma vez por execução e conserva a ordem dos objetos. Os desenhos compartilham faixas de um buffer e a textura do painel. A fila ordena escritas antes do desenho. O bind group mantém os recursos vivos. Ao parar, o descarte dos handles entrega ao wgpu o controle do trabalho em voo. Não há reciclagem manual de memória nem espera explícita por quadro. Preparação significa que o renderer enviou dados para uso, sem certificação de residência física.

## Evidência e reavaliação

Os estudos locais de wgpu 31.0.1 (F1–F4), Bevy 0.19.1 e sua revisão (D3, D5–D6, D9, D12) motivaram a separação entre carga e preparação, a medição de uploads e a retenção explícita. A imutabilidade da sessão permite escrever o uniforme uma vez. Orbit altera apenas o primeiro vetor. Edição ao vivo exigirá invalidar também alvo, contagem, geometria e transformações. O limite de 32 objetos permite listas simples. Não há medição que justifique ECS, thread extra, alocador, streaming, cache global ou captura assíncrona.

Reavaliar com [medições](../T5.md) de cenas maiores, pressão de memória, materiais próprios ou necessidade de substituir uma malha mantendo a cena. O teste de reinício cobre a recriação voluntária. Recuperação automática de dispositivo continua aberta.
