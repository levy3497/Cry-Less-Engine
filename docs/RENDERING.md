# Renderização

## Alvo

Renderizar cenas 3D com controle explícito de recursos e diagnóstico suficiente para agentes identificarem problemas visuais e de desempenho.

Capacidades pretendidas incluem GPU, buffers, texturas, materiais, shaders, câmeras, malhas, luzes, sombras, transformações, culling, LOD e instancing, conforme a necessidade dos projetos de validação.

## Base do MVP

O [ADR 0002](adr/0002-mvp-platform.md) adota wgpu e WGSL. O [protótipo](../experiments/t02-wgpu/README.md) validou a iGPU no Windows e renderização por CPU no Linux. A validação com GPU no Linux permanece pendente.

## Cena mínima da T2.1

O [comando scene](DEVELOPMENT.md#cena-orbit) cria uma janela fixa de 768 × 512. [winit](../src/scene/mod.rs) conduz os eventos e solicita o próximo desenho. O [renderizador](../src/render/mod.rs) escolhe a superfície, envia uma textura RGBA de 128 × 128 e apresenta os quadros. O [shader](../src/render/cube.wgsl) gera as seis faces com dois triângulos cada, projeta os vértices em perspectiva com campo vertical de 40° na demonstração Orbit. O runtime calcula sua câmera a partir do índice do quadro.

Orbit tem um objeto. O [modelo da T3.1](SCENES.md) permite até 32 cubos por cena. O piso é desenhado primeiro e as faces traseiras são descartadas. A sombra é uma aproximação no piso. Um buffer Depth24Plus resolve sobreposições. A sombra aproximada não acompanha a rotação das faces. Ainda não há suporte geral a redimensionamento, recuperação do dispositivo ou carregamento de assets.

Quando solicitada, a captura usa o mesmo pipeline e índice de quadro em uma segunda textura renderizada no mesmo envio. Isso evita exigir cópia da superfície. A captura não inclui a composição final do desktop. O buffer de leitura só é alocado no quadro solicitado.

## Decisões pendentes

- Forward, deferred ou abordagens combinadas.
- Modelo de materiais e escopo de PBR.
- Iluminação e sombras.
- Backends e requisitos mínimos de GPU.
- Gestão de VRAM, streaming e fallback.
- Política para shaders e compatibilidade.

## Prototipagem e evidências

Antes de fixar a arquitetura, comparar um protótipo mínimo de janela, dispositivo, câmera, malha e textura. Registrar qualidade visual, tempos de CPU/GPU, memória, limitações de driver, versões das dependências e configuração do sistema. Consulte [BENCHMARKS.md](BENCHMARKS.md).

## Verificação da T2.1

Em 18/12/2026, Rust 1.100.1, x86-64. A CLI passou em quatro testes no Windows e cinco no Linux, que inclui a falha sem display. A compilação Linux foi cruzada e os testes rodaram em Debian sob QEMU. Foram verificados também rustfmt, Clippy no Windows e actionlint.

| Ambiente | Resultado do quadro 3 | SHA-256 da captura PPM |
| --- | --- | --- |
| Windows 11, Radeon 680M, Vulkan e D3D12 | 768 × 512, saída 0 nas duas APIs | `d57bfefc9117008dba2c9767fade7d8d8bd7e51964b8f158a35be3d4e476b587` |
| Debian 12, lavapipe, Weston 10 e Xvfb em execuções separadas | 768 × 512, saída 0 nos dois servidores | `17f268c233604c8c5cf59a2d1bea05b85bc08bea538497ed02aadc33407aa2ce` |

Os hashes diferem entre plataformas. O [teste gráfico](../ci/display.sh) verifica conexão efetiva, Vulkan, quadro, tamanho e cores do painel e da marca. Também foram executados oito quadros consecutivos em cada servidor Linux. No Windows a captura mudou com a câmera no quadro 60 e a tentativa de sobrescrever o arquivo retornou erro sem modificar o original. Não houve medição de desempenho nem teste de GPU dedicada ou GPU física Linux.
