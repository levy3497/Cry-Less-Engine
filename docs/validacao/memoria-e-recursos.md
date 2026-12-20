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

A resolução de abertura é limitada a 2.073.600 pixels, com até 4.096 por lado. No limite de área, uma textura de cor RGBA8 ou BGRA8 ocupa até cerca de 7,9 MiB de dados lógicos. Uma leitura de captura usa menos de 9 MiB incluindo alinhamento de linhas. O PPM RGB8 contém até cerca de 5,9 MiB de pixels. A superfície e a profundidade são recursos adicionais cujo custo depende do dispositivo. O limite da captura e os [limites de entrada da cena](../decisoes/0006-scene-meshes.md) cobrem alocações específicas.
