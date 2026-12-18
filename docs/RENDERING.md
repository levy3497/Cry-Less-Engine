# Renderização

## Alvo

Renderizar cenas 3D com controle explícito de recursos e diagnóstico suficiente para agentes identificarem problemas visuais e de desempenho.

Capacidades pretendidas incluem GPU, buffers, texturas, materiais, shaders, câmeras, malhas, luzes, sombras, transformações, culling, LOD e instancing, conforme a necessidade dos projetos de validação.

## Candidatas, ainda não aprovadas

- **wgpu:** candidata para abstração gráfica multiplataforma.
- **WGSL:** opção de linguagem de shader associada à candidata wgpu.

A adequação deve ser demonstrada nos alvos Windows e Linux e em hardware representativo, inclusive GPUs integradas. Nenhuma dessas ferramentas é dependência aprovada ainda.

## Decisões pendentes

- Forward, deferred ou abordagens combinadas.
- Modelo de materiais e escopo de PBR.
- Iluminação e sombras.
- Backends e requisitos mínimos de GPU.
- Gestão de VRAM, streaming e fallback.
- Política para shaders e compatibilidade.

## Prototipagem e evidências

Antes de fixar a arquitetura, comparar um protótipo mínimo de janela, dispositivo, câmera, malha e textura. Registrar qualidade visual, tempos de CPU/GPU, memória, limitações de driver, versões das dependências e configuração do sistema. Consulte [BENCHMARKS.md](BENCHMARKS.md).
