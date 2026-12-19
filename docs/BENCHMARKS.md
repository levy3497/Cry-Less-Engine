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

Registrar revisão, tipo de ambiente, plataforma, backend, resolução, qualidade, assets, carga, duração, perfil e ferramenta de medição. Especificações de hardware podem caracterizar runners públicos ou ambientes de referência autorizados. Para máquinas pessoais, seguir a [política de publicação](../CONTRIBUTING.md#informações-públicas). Comparações com outras engines exigem condições e recursos visuais equivalentes.

O [ensaio de regressão conduzido por agente](AGENT_VALIDATION.md) complementa as medições de runtime com tempo para encontrar e reproduzir a falha, chamadas, intervenções humanas e verificação independente da correção.

## Critérios quantitativos

Metas e limiares de regressão estão pendentes até existirem protótipos e medições iniciais. Não publicar números estimados como resultados.

A [rodada local da T5 inicial](T5.md) registra carga de cenas, alocações, uploads e intervalos de apresentação em Windows.

O [controle P0](T5.md#medição-de-sessão-sem-gpu) mede bytes, duração de criação e liberação e pico do processo Rust no Windows com [session.ps1](../tools/t5/session.ps1). Compare binários da T5 inicial e do P0 no mesmo perfil. O HEAD anterior às malhas não atende à carga. Em builds com revisão de cena, a sonda copia a revisão da criação para a liberação. O tempo inclui essa extração pelo cliente e os bytes de criação incluem a revisão. Para medir o volume de consultas completas e resumidas na sessão e no SDK, veja o [segundo controle](T5.md#controle-de-consultas-e-diagnósticos).

A T5-07 compara malhas compartilhadas, cópias e definições sem referência e separa os processos Rust e Node.js. Consulte os [comandos e medidas por cenário](T5.md#t5-07--referências-e-ciclos-de-carga). As amostras de reserva privada e conjunto de trabalho incluem componentes carregados no processo, como o driver. A opção `CRYLESS_BENCH_GPU_COUNTERS=1` coleta separadamente os contadores de memória gráfica por PID quando o Windows oferece essa informação.
