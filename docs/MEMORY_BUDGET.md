# Memória e recursos

## Princípio

RAM e VRAM são recursos arquiteturais. Reduzir consumo sem considerar custo de CPU, latência e qualidade pode piorar o resultado. Otimizações devem partir de medições.

## Estratégias propostas

- Carregar sob demanda e descarregar recursos que não são mais necessários.
- Reutilizar buffers e limitar caches.
- Evitar cópias e alocações excessivas.
- Usar estruturas compactas e processamento em lote quando apropriado.
- Fazer culling antes de trabalho dispendioso.
- Aplicar streaming, mipmaps, compressão e LOD conforme suporte e qualidade.
- Manter ferramentas de desenvolvimento fora do runtime mínimo.

## Medição

Reportar, por subsistema e cenário:

- RAM de processo, pico e crescimento ao longo da sessão.
- VRAM quando disponível, incluindo buffers e texturas.
- Número e tamanho de alocações quando instrumentação permitir.
- Tempo de carregamento, geração e descarregamento.
- Impacto correspondente em CPU, GPU e frame time.

## Orçamentos numéricos

Nenhuma meta numérica foi aprovada. Valores devem ser estabelecidos depois de um protótipo, com casos de uso, hardware e método definidos. Não registrar estimativas antigas como resultados.

Veja a [política de retenção de malhas](adr/0006-scene-meshes.md) e as [medições da T5 inicial](T5.md). Os limites do documento JSON restringem a entrada e não representam um orçamento global de RAM ou VRAM.

No [controle P0](T5.md#medição-de-sessão-sem-gpu), a mediana do pico de conjunto de trabalho Rust subiu 88 KiB com 500 faces. Repetir com amostragem entre liberações na T5-07. O limite de entrada não cobre desserialização, saída ou cópias do SDK. As duas codificações de triângulos convergem para as mesmas posições em CPU. A forma compacta decodifica cada face em um bloco temporário de 36 bytes.
