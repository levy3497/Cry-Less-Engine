# Renderização

A engine usa wgpu, WGSL e winit nos backends Vulkan (Windows/Linux) e D3D12 (Windows). O renderer lê o estado de apresentação da cena: geometria, transformações, câmera, materiais, poses e texto. Não decide regras de jogo.

## Geometria, materiais e recursos

A cena pode usar cubos procedurais, triângulos locais, formas prontas e malhas GLB do catálogo. Instâncias compartilham definições de geometria. A preparação usa buffers indexados onde aplicável; índices de instância e camadas de pelo são independentes. A câmera exclui objetos estáticos fora do volume visível sem remover oclusores do passe solar. Objetos animados permanecem candidatos devido à deformação.

Os materiais vêm dos dados: `environment.palette`, suas atribuições por objeto e as propriedades dos assets. Há padrões locais, coordenadas de mundo explícitas, cor base, flags de sombra e acabamento sem iluminação. Sem acabamento ou cor de asset, o objeto tem aparência neutra. `panel`, `fur_shell` e `fur_cards` são materiais genéricos, não nomes de um jogo. O contrato está em [cenas](cenas.md) e [ADR 0019](../decisoes/0019-local-materials.md).

O GLB aceita um PNG de cor base embutido, até 1024 × 1024, dentro do subconjunto [ADR 0025](../decisoes/0025-base-color-texture.md); usa mipmaps gerados na carga com filtragem trilinear, `alphaMode: MASK` recorta os texels abaixo de `alphaCutoff`, também na sombra ([ADR 0060](../decisoes/0060-alpha-cutout.md)). Não oferece PBR completo, transparência com mistura (`BLEND`) ou outros mapas. A [animação](animacao.md) deforma vértices na CPU e compartilha a pose entre os passes de cor e profundidade.

## Iluminação e sombra

O sol é direcional; a direção aponta no sentido da propagação da luz. A opção `sun.shadows` ativa o passe de profundidade com projeção ortográfica. A extensão do volume considera os objetos, inclusive oclusores fora da câmera. Materiais controlam projeção e recepção. A precisão depende da extensão da cena e da orientação da luz.

`ambient` oferece cor ambiente, e a cena pode declarar até quatro luzes pontuais com alcance. As luzes pontuais não projetam sombras. O piso procedural também é opcional; é apresentação, não um colisor. Sem sol, o piso de diagnóstico usa sombra aproximada, omitida acima de 128 objetos para limitar o custo por pixel. Veja os [limites de cena](cenas.md#orçamento-de-cena).

## Janela e captura

A área cliente padrão é 768 × 512. Em janela o limite de área é 2.073.600 pixels, em tela cheia 8.294.400, com até 4.096 por dimensão e cotas do dispositivo. Superfície, profundidade, câmera e captura usam a última área física válida. F11 alterna tela cheia sem bordas. Uma área vazia ou fora da cota suspende a apresentação; a simulação pode continuar conforme o modo de execução.

A captura PPM RGB8 não contém a composição do desktop. No caminho padrão o renderer usa uma textura de captura com o mesmo passe; a leitura alinha linhas a 256 bytes e remove preenchimento na conversão. As rotas experimentais de captura direta têm requisitos do backend, descritos no [histórico T5 Nightly](../historico/t5-nightly-captura.md). Uma captura inválida não sobrescreve arquivo existente.

## Recuperação de desenho e captura

`Timeout` e `Occluded` adiam a apresentação enquanto o prazo de captura permitir. `Outdated` admite reconfiguração; erros terminais de superfície ou dispositivo encerram a execução preservando a cena para novo início. Falha de gravação ou mapa durante captura não precisa destruir a execução.

A sessão usa prazo cooperativo de 10 segundos para redraw e leitura, que uma chamada nativa bloqueada pode ultrapassar. No MCP, a espera por resposta é de 30 segundos e o watchdog encerra o processo filho bloqueado por 60 segundos. Consulte o [contrato de recuperação](../decisoes/0010-run-recovery.md) e [MCP](mcp.md).

## Verificação

Os jobs gráficos em Linux exercitam Wayland e X11 com Vulkan por software. O teste interno `offscreen_pixels` usa o mesmo passe sem uma superfície de janela; execute em ambiente com adapter disponível:

```sh
cargo test --locked --bin cryless offscreen_pixels -- --ignored --nocapture
```

As provas de projetos portáteis, materiais, instâncias, animação e sombra comparam propriedades observáveis do quadro e preservam controles negativos. O relatório de visibilidade distingue total, instâncias submetidas e desenhos de cor. Bytes de upload, número de desenhos e estimativas de orçamento não são medição de residência ou FPS. Use o [guia de analytics](../guias/analytics.md) quando a pergunta for de desempenho e [testes funcionais](../guias/testes-funcionais.md) para cobertura de regressão.

O agente pode observar posições e regiões por texto; essa descrição não avalia a iluminação, a oclusão nem a pose deformada por pixel. A validação de aparência depende de imagem. GPU física e áudio físico exigem verificação independente da CI.
