# 0014 — Orçamento de cena e carregamento em lotes

> **Estado da implementação:** Orçamentos efetivos em [cenas](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#orçamento-de-cena); materiais, texturas e física adicionaram cobranças próprias.

Decisão de 20/12/2026 implementada em #22. Complementa 0011–0013 e substitui as cotas por origem das cenas e malhas.

## Problema

O protocolo restringia a autoria a 32 objetos e 32 malhas e o renderizador confundia índices a partir de 2.048 com camadas de pelo. Aumentar só a constante deixaria validação quadrática, mensagens grandes e um custo proporcional à cena em cada pixel do piso.

## Decisão

O operador configura o orçamento estimado e o trabalho geométrico antes de iniciar o processo. A validação usa tabelas de IDs, contabiliza instâncias e cobra deformação separadamente. Um acréscimo de objetos reutiliza o índice validado. Mudanças de geometria e remoções por prefixo validam uma cópia antes da troca. Cada lote tem sua própria revisão. A carga pode ser interrompida entre lotes e retomada pela aplicação.

A visibilidade usa esferas conservadoras e preserva a posição dos objetos no buffer. A câmera pode excluir objetos estáticos do passe de cor sem remover quem projeta sombras. A codificação de camadas usa stride igual a count + 1, incluindo o slot reservado, e valida a capacidade máxima de 2²⁴ objetos antes de aplicar os orçamentos. A paginação evita repetir toda a geometria nas respostas grandes.

## Alternativas e riscos

Eliminar o limite por mensagem ampliaria o custo de uma única solicitação e dificultaria a recuperação. Descartar oclusores fora da câmera quebraria sombras. A estimativa de memória não inclui toda a alocação de drivers, buffers temporários, cópias transacionais, arquivos ou serialização. A memória real deve ser observada separadamente. Mudanças de malhas e recortes ainda podem custar uma cópia completa. O carregamento é explícito, com a execução parada. Não há troca automática de regiões durante a partida.

## Critérios

Exercitar orçamento abaixo e acima da cota, revisão antiga, GLB com nós compartilhados, edição e leitura paginadas via MCP, reabertura e descarte por câmera. Usar tools/benchmarks/scene_scale.py em release e repetir com --shared. Reavaliar se a fragmentação dos desenhos visíveis, a deformação ou o trabalho de sombra dominarem o tempo de quadro.
