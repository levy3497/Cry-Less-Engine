# Renderização

## Alvo

Renderizar cenas 3D com controle explícito de recursos e diagnóstico suficiente para agentes identificarem problemas visuais e de desempenho.

Capacidades pretendidas incluem GPU, buffers, texturas, materiais, shaders, câmeras, malhas, luzes, sombras, transformações, culling, LOD e instancing, conforme a necessidade dos projetos de validação.

## Base do MVP

O [ADR 0002](adr/0002-mvp-platform.md) adota wgpu e WGSL. O [protótipo](../experiments/t02-wgpu/README.md) validou a janela no Windows e renderização por CPU no Linux. A validação com GPU no Linux permanece pendente.

## Cena mínima da T2.1

O [comando scene](DEVELOPMENT.md#cena-orbit) cria uma janela fixa de 768 × 512. [winit](../src/scene/mod.rs) conduz os eventos e solicita o próximo desenho. O [renderizador](../src/render/mod.rs) escolhe a superfície, envia uma textura RGBA de 128 × 128 e apresenta os quadros. O [shader](../src/render/cube.wgsl) gera as seis faces com dois triângulos cada, projeta os vértices em perspectiva com campo vertical de 40° na demonstração Orbit. O runtime calcula sua câmera a partir do índice do quadro.

Orbit tem um objeto. O [modelo da T3.1](SCENES.md) permite até 32 cubos por cena. O piso é desenhado primeiro e as faces traseiras são descartadas. Com a câmera acima de Y = −1, o piso é opaco. Fragmentos abaixo dele são descartados e objetos inteiramente enterrados não lançam sombra. A câmera no plano ou abaixo vê o fundo sem piso. A colisão do jogo de validação é calculada pela simulação em XZ. A sombra é uma aproximação no piso. Um buffer Depth24Plus resolve sobreposições. A sombra aproximada não acompanha a rotação das faces. Ainda não há suporte geral a redimensionamento, recuperação do dispositivo ou importação de materiais.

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
| Windows, Vulkan e D3D12 | 768 × 512, saída 0 nas duas APIs | `d57bfefc9117008dba2c9767fade7d8d8bd7e51964b8f158a35be3d4e476b587` |
| Debian 12, lavapipe, Weston 10 e Xvfb em execuções separadas | 768 × 512, saída 0 nos dois servidores | `17f268c233604c8c5cf59a2d1bea05b85bc08bea538497ed02aadc33407aa2ce` |

Os hashes diferem entre plataformas. O [teste gráfico](../ci/display.sh) verifica conexão efetiva, Vulkan, quadro, tamanho e cores do painel e da marca. Também foram executados oito quadros consecutivos em cada servidor Linux. No Windows a captura mudou com a câmera no quadro 60 e a tentativa de sobrescrever o arquivo retornou erro sem modificar o original. Não houve medição de desempenho nem teste de GPU dedicada ou GPU física Linux.

## Malhas na T5 inicial

O [ADR 0006](adr/0006-scene-meshes.md) acrescenta triângulos em espaço local. O shader acessa posições por índice de vértice num buffer de armazenamento somente leitura. A instância zero mantém o desenho procedural do piso e dos cubos. Os demais índices identificam o objeto da malha. Há um desenho por objeto de malha e cubos consecutivos podem compartilhar um desenho. A ordem de profundidade é preservada. A normal plana de cada triângulo vem da CPU. Seus três componentes ocupam os campos W das três posições no buffer. O shader aplica a escala inversa antes da rotação. O mesmo painel é mapeado por face com UVs fixas. A sombra continua aproximada pelo tamanho do cubo unitário escalado, inclusive para outras formas.

Cada posição empacotada ocupa 16 bytes lógicos. Sem malhas, há uma ligação mínima de 16 bytes sem upload de posições. O vetor temporário é descartado após a inicialização. A cena fixa envia o uniforme no primeiro quadro. Quando muda a posição da câmera orbital, atualiza-se apenas o primeiro vetor de 16 bytes. Quando muda o alvo, escreve-se o segundo vetor de 16 bytes. Uma transformação ou realce do jogador atualiza apenas o slot de 48 bytes correspondente. Quadros com os mesmos parâmetros não geram escritas. Contagem, ordem e malhas são preparadas ao iniciar a execução.

Em [It Was Right There](games/it-was-right-there/README.md), a câmera é fixa, o piso marca a borda do pátio e a meta verde tem contorno. O cubo muda de cor na vitória. A captura continua com dois passes. O PPM reserva o espaço dos pixels antes da conversão. Falhas de captura preservam o código `capture` e podem detalhar `stage` como `poll`, `callback`, `map`, `range` ou `file`. A sessão não substitui mais toda falha por uma dica sobre o diretório. Uma falha gráfica confirmada continua com código `gpu`. A classificação detalhada dos erros assíncronos e a recuperação de superfície continuam abertas.

## Recuperação de desenho e captura

`Timeout` e `Occluded` adiam o quadro e preservam a captura pendente enquanto houver prazo. A próxima tentativa ocorre após uma pausa de 32 ms. `Outdated` permite uma reconfiguração consecutiva antes de encerrar a execução. Erros terminais de superfície ou dispositivo encerram a execução e preservam a cena em sessão para outro início. Um erro de escrita ou mapa durante a captura preserva a execução.

Na sessão, a solicitação de quadro usa um prazo cooperativo de 10 segundos compartilhado pelo redraw e pela leitura da GPU. Uma API nativa bloqueada pode ultrapassar esse prazo. Em MCP, o processo filho é encerrado pelo adaptador quando chega a 60 segundos sem resposta.

A publicação do PPM usa um temporário exclusivo no mesmo diretório e um link físico no nome final. Isso exige um sistema de arquivos com suporte a links físicos. Colisão de nome preserva o arquivo existente. Falha de escrita remove o temporário quando possível e não publica o nome final. Um encerramento forçado pode deixar um arquivo `.part`. Limpe esse arquivo após o término da sessão.
