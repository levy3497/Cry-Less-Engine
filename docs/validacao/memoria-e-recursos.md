# Memória e recursos

A engine usa orçamentos de admissão, geometria compartilhada, instâncias, paginação e descarte por câmera. Os orçamentos limitam entradas e estimativas de trabalho; não equivalem a limites de RAM ou VRAM do processo.

## Limites de entrada

| Recurso | Capacidade |
| --- | --- |
| Pedido JSON | 65.536 bytes por pedido; a leitura paginada evita respostas integrais |
| Cena | 128 MiB estimados (operador pode configurar até 512 MiB) e 4 milhões de faces instanciadas (até 32 milhões) |
| Pose | até 250.000 vértices animados |
| Texturas de cena | até 32 MiB; até 8 PNG base color por GLB, somando no máximo 4 MiB de pixels (um 1024 × 1024) |
| Importador | 16 MiB de entrada, 96 MiB de memória linear e limite de trabalho e tempo |
| Física | até 32 colisores, incluindo até 16 dinâmicos |
| Abertura | até 4.096 pixels por lado, 2.073.600 pixels em janela ou 8.294.400 em tela cheia |

A estimativa inclui dados de cena, geometria, pose, materiais e física calculada segundo as regras do [orçamento](../referencia/cenas.md#orçamento-de-cena). Os limites de buffers e dispositivos permanecem independentes. RAM real inclui drivers, cópias, alocações e serialização.

## Medição

- RAM de processo, pico e crescimento após reabrir e reiniciar.
- VRAM e buffers quando observáveis, sem confundir bytes transferidos com residência.
- Tempo de carregamento, simulação, pose, culling, apresentação e captura.
- Desenho de geometria simples compartilhada e carga com conteúdo distinto, sem extrapolar de uma para a outra.

Use o [tutorial de analytics](../guias/analytics.md) e preserve o mesmo cenário, backend, resolução e revisão. Relatórios locais ficam privados. Decisões de otimização e novos limites devem ter controle funcional e medida antes/depois.
