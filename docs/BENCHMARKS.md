# Benchmarks e validação

## Objetivo

Demonstrar com evidências se a engine atende a metas de desempenho e se agentes conseguem realizar tarefas reais. Ser escrita em Rust não é, por si só, evidência de eficiência.

## Métricas candidatas

- RAM: uso atual, pico e crescimento.
- VRAM: alocações e pressão de recursos quando mensuráveis.
- CPU e GPU: tempo por frame e por subsistema.
- Inicialização e carregamento de cenas.
- Entidades por segundo e memória por entidade.
- Draw calls, custo de texturas, geração de geometria e simulação.
- Autonomia: tarefas concluídas, falhas, correções necessárias e intervenções humanas.

## Cenários de validação

1. Jogo 3D pequeno com personagens, física e animação.
2. Mundo voxel procedural com chunks, geração de malha, culling e streaming.
3. Cena com materiais e iluminação mais elaborados.

Um benchmark voxel isolado não demonstra generalidade.

## Protocolo

Registrar commit, sistema operacional, CPU, GPU, memória, versão do driver, resolução, qualidade, assets, carga, duração, configuração e ferramenta de medição. Comparações com outras engines só são válidas quando as condições e os recursos visuais são equivalentes.

## Critérios quantitativos

Metas e limiares de regressão estão pendentes até existirem protótipos e medições iniciais. Não publicar números estimados como resultados.
