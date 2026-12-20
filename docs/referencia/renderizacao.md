# Renderização

## Alvo

Renderizar cenas 3D com controle explícito de recursos e diagnóstico suficiente para agentes identificarem problemas visuais e de desempenho.

Capacidades pretendidas incluem GPU, buffers, texturas, materiais, shaders, câmeras, malhas, luzes, sombras, transformações, culling, LOD e instancing, conforme a necessidade dos projetos de validação.

## Base do MVP

O [ADR 0002](../decisoes/0002-mvp-platform.md) adota wgpu e WGSL. O [protótipo](../historico/prototipos/wgpu-window/README.md) validou a janela no Windows e renderização por CPU no Linux. A validação com GPU no Linux permanece pendente.

## Cena mínima da T2.1

O [comando scene](../guias/desenvolvimento.md#cena-orbit) cria uma janela redimensionável com tamanho de abertura configurável e padrão de 768 × 512. [winit](../../src/scene/mod.rs) conduz os eventos e solicita o próximo desenho. O [renderizador](../../src/render/mod.rs) escolhe a superfície, envia uma textura RGBA de 128 × 128 e apresenta os quadros. O [shader](../../src/render/cube.wgsl) gera as seis faces com dois triângulos cada, projeta os vértices em perspectiva com campo vertical de 40° na demonstração Orbit. O runtime calcula sua câmera a partir do índice do quadro. A superfície e a profundidade passaram a acompanhar a última área física válida antes do próximo quadro; o relatório passou a preservar as dimensões do último quadro apresentado. A razão largura/altura da área efetiva serve à projeção de cubos e malhas e aos raios do piso. O campo visual vertical da câmera é preservado.

Orbit tem um objeto. O [modelo da T3.1](cenas.md) permite até 32 cubos por cena. O piso é desenhado primeiro e as faces traseiras são descartadas. Com a câmera acima de Y = −1, o piso é opaco. Fragmentos abaixo dele são descartados e objetos inteiramente enterrados não lançam sombra. A câmera no plano ou abaixo vê o fundo sem piso. A colisão do jogo de validação é calculada pela simulação em XZ. A sombra é uma aproximação no piso. Um buffer Depth24Plus resolve sobreposições. A sombra aproximada não acompanha a rotação das faces. A recuperação do dispositivo e a importação de materiais continuam abertas.

Quando solicitada, a captura usa o mesmo pipeline e índice de quadro em uma segunda textura renderizada no mesmo envio. Isso evita exigir cópia da superfície. A captura não inclui a composição final do desktop. O buffer de leitura só é alocado no quadro solicitado. O passo da cópia é arredondado para múltiplos de 256 bytes. A conversão para RGB8 descarta o preenchimento linha a linha. A 641 × 480, a leitura usa linhas de 2.816 bytes, das quais 2.564 correspondem a pixels.

## Tela cheia

A tela cheia sem bordas passou a usar a área física concedida pelo sistema de janelas, com até 4.096 pixels por lado e 8.294.400 pixels no total, sujeitos aos limites de textura e buffer do dispositivo. O orçamento de 2.073.600 pixels foi mantido em modo janela. Superfície, profundidade, projeção e captura continuaram a partir da mesma área efetiva do quadro.

## Decisões pendentes

- Forward, deferred ou abordagens combinadas.
- Modelo de materiais e escopo de PBR.
- Iluminação e sombras.
- Backends e requisitos mínimos de GPU.
- Gestão de VRAM, streaming e fallback.
- Política para shaders e compatibilidade.

## Verificação

Use os [testes gráficos](../guias/desenvolvimento.md#integração-contínua) para conferir o desenho e a captura. Não publique saídas brutas; elas podem incluir dados do dispositivo ou do ambiente.

## Malhas na T5 inicial

O [ADR 0006](../decisoes/0006-scene-meshes.md) acrescenta triângulos em espaço local. O shader acessa posições por índice de vértice num buffer de armazenamento somente leitura. A instância zero mantém o desenho procedural do piso e dos cubos. Os demais índices identificam o objeto da malha. Há um desenho por objeto de malha e cubos consecutivos podem compartilhar um desenho. A ordem de profundidade é preservada. A normal plana de cada triângulo vem da CPU. Seus três componentes ocupam os campos W das três posições no buffer. O shader aplica a escala inversa antes da rotação. O mesmo painel é mapeado por face com UVs fixas. A sombra continua aproximada pelo tamanho do cubo unitário escalado, inclusive para outras formas.

Cada posição empacotada ocupa 16 bytes lógicos. Sem malhas, há uma ligação mínima de 16 bytes sem upload de posições. O vetor temporário é descartado após a inicialização. A cena fixa envia os parâmetros no primeiro quadro pelo [buffer de instâncias](../decisoes/0011-instance-buffer.md). Quando muda a posição da câmera orbital, atualiza-se apenas o primeiro vetor de 16 bytes. Quando muda o alvo, escreve-se o segundo vetor de 16 bytes. A razão de aspecto fica no terceiro vetor de 16 bytes. A escrita desse vetor é independente dos slots de objetos e do buffer de malhas. Uma transformação ou realce do jogador atualiza apenas o slot de 48 bytes correspondente. Quadros com os mesmos parâmetros não geram escritas. Contagem, ordem e malhas são preparadas ao iniciar a execução.

Em [It Was Right There](../games/it-was-right-there/README.md), a câmera é fixa, o piso marca a borda do pátio e a meta verde tem contorno. O cubo muda de cor na vitória. A captura continua com dois passes. O PPM reserva o espaço dos pixels antes da conversão. Falhas de captura preservam o código `capture` e podem detalhar `stage` como `poll`, `callback`, `map`, `range` ou `file`. A sessão não substitui mais toda falha por uma dica sobre o diretório. Uma falha gráfica confirmada continua com código `gpu`. A classificação detalhada dos erros assíncronos e a recuperação de superfície continuam abertas.

## Recuperação de desenho e captura

`Timeout` e `Occluded` adiam o quadro e preservam a captura pendente enquanto houver prazo. A próxima tentativa ocorre após uma pausa de 32 ms. `Outdated` permite uma reconfiguração consecutiva antes de encerrar a execução. Erros terminais de superfície ou dispositivo encerram a execução e preservam a cena em sessão para outro início. Um erro de escrita ou mapa durante a captura preserva a execução.

Na sessão, a solicitação de quadro usa um prazo cooperativo de 10 segundos compartilhado pelo redraw e pela leitura da GPU. Uma API nativa bloqueada pode ultrapassar esse prazo. Em MCP, o processo filho é encerrado pelo adaptador quando chega a 60 segundos sem resposta.

A publicação do PPM usa um temporário exclusivo no mesmo diretório e um link físico no nome final. Isso exige um sistema de arquivos com suporte a links físicos. Colisão de nome preserva o arquivo existente. Falha de escrita remove o temporário quando possível e não publica o nome final. Um encerramento forçado pode deixar um arquivo `.part`. Limpe esse arquivo após o término da sessão.

### Apresentação por identidade

O jogo fornece um descritor de apresentação com IDs de objetos, materiais de fallback, títulos e opção de preenchimento do piso. A simulação atualiza o jogador pelo ID. O renderer conserva os slots de geometria durante a execução e envia a contagem positiva separada da opção de piso. O material explícito tem prioridade sobre o fallback. O teste presentation_survives_reordering cobre a troca de ordem antes de preparar a geometria.

### Prova gráfica sem janela

O passe ScenePass prepara geometria e materiais e codifica o desenho para a textura fornecida. A janela continua responsável pela superfície, apresentação e recuperação. O teste de integração interno cria o dispositivo sem display e usa o mesmo passe, layout de linhas e conversão PPM. Rode `cargo test --locked --bin cryless offscreen_pixels -- --ignored --nocapture` com Vulkan ou com WGPU_BACKEND=dx12 no Windows. A ausência de adapter falha o teste. O teste confere cor da meta, fundo após deslocamento e larguras 641 e 768. Essa prova interna não adiciona uma opção à CLI.

### Sombra direcional no piso

Com `sun.shadows` ativo, o passe de profundidade usa projeção ortográfica na base da luz, textura Depth32Float de 1024 × 1024 e a mesma geometria do passe de cor. O volume cobre as esferas dos objetos e as projeções no piso para raios descendentes fora da faixa rasante. O piso e marcadores de meta não projetam sombra. A comparação usa uma amostra, bias constante 2, inclinação 1 e tolerância normalizada 0,0005. Fora do volume não há sombra. Esse primeiro receptor é o piso analítico. A precisão diminui em cenas extensas ou com luz quase horizontal. O teste offscreen_pixels verifica seis pontos do piso sob luz invertida, rotação de 90 graus, sombra desligada e ausência de objeto.

### Geometria indexada

A entrada interna com mais de 1.024 faces usa índices u32 e vértices com posição, normal e UV. A conversão das faces preserva os atributos por canto. O material continua selecionado por objeto. Os passes de cor e sombra compartilham índices. A malha pequena do esquema 1 mantém o empacotamento de 16 bytes por posição. O teste de equivalência repete as seis faces de uma pirâmide 171 vezes e verifica o PPM. A carga serve para verificar desenho, sem estimar desempenho de modelos complexos.

### Visibilidade

A câmera exclui esferas estáticas completamente fora do volume visível. Objetos animados continuam candidatos porque a pose pode ultrapassar a esfera original. O passe solar mantém os oclusores fora da câmera. Sem sol, a sombra de contato aproximada do piso de diagnóstico é omitida acima de 128 objetos para evitar um laço por objeto em cada pixel. Use sun.shadows para sombras em cenas maiores. O relatório gráfico inclui visibility.total, visibility.submitted e visibility.color_draws. A contagem de desenhos inclui o piso e exclui camadas extras de pelo. Objetos parcialmente visíveis ou encobertos podem continuar na contagem.
