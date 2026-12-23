# T6 · Resolução e apresentação verificável

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

**Primeira entrega integrada.** A T6-01 fixou a linha de base. A T6-02 e a T6-03 entregaram resolução de abertura no escopo da [issue #13](https://github.com/levy3497/Cry-Less-Engine/issues/13). O jogo de referência (removido em 12/2026) fornece os critérios funcionais. A T6-04 tratou redimensionamento e retomada em PR separado após a base T6-02–03.

## Problemas e ordem de trabalho

| Problema observado | Evidência na linha de base | Entrega |
| --- | --- | --- |
| Imagem de 768 × 512 sem ajuste pelo usuário | Na base, a CLI e a sessão criavam a mesma janela fixa. Superfície, profundidade, leitura e relatório usavam dimensões constantes; o shader projetava com aspecto 3:2. | T6-02 e T6-03 no mesmo PR de resolução inicial. |
| Janela com espaço reduzido em escala alta ou mudança de monitor | Na base, as duas rotas usavam tamanho físico fixo e não havia contrato para alteração durante a execução. | T6-04 em PR próprio com redimensionamento, DPI e retomada. |
| Jogador e meta têm cores próximas na vitória | As capturas da T5 mostram que o cubo muda para verde sobre a área já verde. O estado estruturado informa vitória. | T6-06a, feedback de vitória distinguível na própria captura. |
| Sombra forte sob o marcador e aproximação que ignora o contorno real | A sombra do piso usa dimensões da caixa e um deslocamento. A forma não acompanha a rotação. | T6-06b, corrigir primeiro o caso do marcador e medir o custo. |
| Iluminação e materiais oferecem pouca liberdade de apresentação | Piso e objetos usam regras fixas de iluminação. As cenas têm uma textura de painel e estilos específicos do jogo. | T6-06c e T6-06d, cada uma com cena e objetivo visual independentes. |
| O jogo não tem sinal sonoro de vitória | O roteiro verifica estado, captura e reset. Nenhum subsistema de áudio participa da transição. | T6-06f, um evento de jogo com sinal audível e vida útil verificável. |
| A captura depende de desenho, leitura e gravação | O runtime usa um alvo separado de captura. | Validar o contrato funcional antes de escolher alguma otimização. |

## T6-01 · Fixar a linha de base

Em um checkout limpo, executar Orbit, Pair, a demonstração MCP e o replay. Verificar os passos, a captura e o reset pelo roteiro do jogo (removido em 12/2026). Usar a CI como referência pública; não anexar perfis, logs brutos, inventário de hardware ou medições de máquinas pessoais.

## T6-02 e T6-03 · Primeira entrega de resolução

A T6-02 prepara projeção, alvos e leitura com testes internos. A T6-03 conecta as rotas públicas e verifica a compatibilidade com os chamadores existentes.

### Contrato da configuração

- A CLI gráfica de `scene` e `game play` aceita `--width N --height N`. Use `width` e `height` em `run.start` na sessão JSON e em `run_start` no MCP. O par é opcional. A omissão usa `768 × 512`. A configuração pertence à execução e a cena do esquema 1 continua sendo reutilizável.
- Cada dimensão é um inteiro de 1 a 4.096 pixels físicos da área cliente. A área pode ter até 2.073.600 pixels. A CLI e a sessão rejeitam pares parciais, valores inválidos e overflow. O MCP valida os campos individuais no SDK e repassa o par para a validação de área no Rust. A configuração gráfica também verifica o limite de textura e de buffer do dispositivo.
- O renderer usa a área cliente física informada na abertura. Os campos `width` e `height` descrevem o tamanho efetivo. Quando houver ajuste, o relatório inclui `requested_width` e `requested_height`. Área inicial vazia ou fora dos limites retorna `surface_size`. Quando o início falha, a cena permanece parada e pode ser iniciada de novo.
- Nessa primeira entrega a janela permaneceu fixa. Leitura sem janela, replay e formato da cena continuaram independentes da configuração gráfica.

### Projeção, profundidade e captura

Derivar superfície, profundidade, alvo de captura e metadados da mesma dimensão efetiva. Preservar o FOV vertical da câmera e calcular o horizontal pela razão largura/altura. A mesma projeção serve aos cubos procedurais, às malhas e aos raios do piso. Alterar parâmetros de projeção sem reenviar a geometria ou invalidar os dados de objetos estáticos.

No PPM, o cabeçalho e o conteúdo devem concordar com o tamanho do quadro capturado. Alinhar o passo de leitura da GPU por linha e descartar o excedente de cada linha antes da conversão RGBA/BGRA para RGB. Para `641 × 480`, cada linha tem 2.564 bytes úteis na leitura RGBA e 2.816 bytes com alinhamento de 256. O RGB final tem `641 × 480 × 3` bytes. Conferir as últimas colunas e a passagem entre linhas. Preservar a publicação atômica e o comportamento em erro de escrita.

### Matriz de aceite da primeira entrega

| Verificação | Resultado que aprova |
| --- | --- |
| Omissão e compatibilidade | CLI, sessão JSON e SDK continuam em 768 × 512. Orbit, Pair e T4.2 passam. A imagem padrão preserva enquadramento e regiões de referência no mesmo backend. |
| Tamanho e proporção | 641 × 480, 1280 × 720 e 1920 × 1080 nos ambientes que comportem a área cliente. Janela, relatório e PPM concordam com o tamanho concedido. Uma geometria frontal de calibração preserva a razão dos lados. Jogador, passagem e meta permanecem identificáveis nas proporções de aceite. |
| Entradas inválidas e recuperação | Par parcial, zero, negativo, fracionário, acima dos limites e cálculo fora da faixa recebem erro estruturado. Um pedido válido seguinte inicia a mesma cena sem estado parcial. |
| Controle da partida | No 191, `em_jogo` em XZ `[0.5625, -2.5]`. No 192, `vitoria` em `[0.5, -2.5]` e posição congelada até o reset. O reset avança a rodada e retorna a passo 0, XZ `[0, 3]`. Capturar e consultar mantêm rodada, passo e posição. |
| Memória e regressão | Executar as suítes Rust e MCP e a matriz gráfica disponível. Registrar toda configuração ajustada pelo sistema. Medir início, quadro e captura nas resoluções aceitas e anotar qualquer aumento sem explicação pela área ou pela leitura. |

### Evidência da primeira entrega

| Ambiente | Resultado |
| --- | --- |
| Linha de base `e16703b` | Orbit, Pair, sessão e demo T4.2 em Wayland e X11 com Vulkan por software. O replay sem janela reproduziu os sete pontos de controle. |
| Linux em WSL, Wayland e X11 | A matriz de CLI passou nas três resoluções com Vulkan por software. Os PPM padrão de Orbit e Pair coincidiram byte a byte com a linha de base. O replay também coincidiu. Os dois testes gráficos Rust, a suíte MCP e a demo T4.2 passaram nos dois displays. |
| Windows, D3D12 e Vulkan | A matriz de CLI e a suíte MCP com janela passaram nos dois backends. A calibração conferiu as proporções do cubo e da malha em todas as resoluções. |
| Contrato e captura | As regressões cobrem entradas rejeitadas, preservação de cena parada, novo início válido, alinhamento de 641 pixels em RGBA/BGRA e tamanho do PPM. Na partida comandada, captura e consulta preservam rodada, passo e posição. |

A matriz usa [ci/resolution.mjs](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/ci/resolution.mjs), executado também pelo [roteiro gráfico de CI](../../ci/display.sh). Os tamanhos pedidos coincidiram com os efetivos na matriz padrão, inclusive com escala inicial 2 no Weston. Em outro ensaio, o Weston headless com `kiosk-shell.so` e saída de 1024 × 768 substituiu o pedido de 641 × 480 por 1024 × 768. A CLI e a sessão reportaram o pedido e a área efetiva. A suíte MCP e a demo T4.2 também passaram nesse compositor, usando a área efetiva para validar as capturas. Os cabeçalhos do PPM refletiram a área efetiva, e a sessão confirmou o tamanho de todo o arquivo. A matriz confere a visibilidade do jogador e da meta. A inspeção visual no Windows com D3D12 confirmou a leitura da passagem nos passos 0, 96 e 152 nas três resoluções. O roteiro comandado confirmou posições e passos. A validação em Linux com GPU física continua aberta.

Para a coleta de custo, repita Orbit com 1 quadro para medir a duração do processo até a apresentação inicial e o encerramento. Em outra execução, use 12 quadros e captura no último, com `CRYLESS_STAGE_PROFILE=1`. As etapas `readback_wait`, `convert` e `publish` isolam o trabalho após a apresentação do quadro capturado. Na coleta local em D3D12, foram feitas cinco execuções por resolução, incluindo o padrão. A cadência ficou próxima da sincronização vertical e o custo da captura aumentou com a área. A coleta é exploratória. Um orçamento de desempenho exige medições em hardware de referência.

## T6-04 · Redimensionamento, DPI e retomada

A janela passou a aceitar redimensionamento. O renderer passou a aplicar a última área física válida antes do quadro seguinte, atualizar superfície, profundidade e projeção e evitar reconfigurar tamanhos repetidos. O relatório e o PPM passaram a usar as dimensões do quadro apresentado. A área cliente continua sujeita ao orçamento de 4.096 pixels por lado e 2.073.600 pixels, além dos limites do dispositivo; uma área vazia ou fora desse orçamento passou a suspender a apresentação até voltar a ser válida.

A suspensão detectada por tamanho zero, oclusão ou minimização passou a impedir novos quadros. Na sessão, a captura passou a esgotar o prazo com erro recuperável sem publicar arquivo parcial; a restauração preservou o ID. No teclado, a suspensão passou a limpar entrada e relógio. O estado comandado permaneceu inalterado durante resize, suspensão e captura. A detecção depende das notificações e da consulta disponíveis no sistema de janelas: no Wayland, `is_minimized` não fornece estado e a minimização pode não ser comunicada. Nesse caso a engine não pode garantir a suspensão até receber sinal utilizável do compositor.

No Windows, o ensaio (removido em 12/2026) passou com Vulkan e D3D12: redimensionou 641 × 480 para 803 × 521 no passo 191, verificou cabeçalho e tamanho das capturas, minimizou, confirmou timeout sem arquivo, restaurou, e verificou vitória e reset. Os testes existentes conferiram limpeza de entrada e relógio e atualização da projeção. Em X11 com Xvfb e Vulkan por software, um ensaio independente passou por resize, oclusão total, timeout de captura, restauração e sequência 191/192/reset. Em Wayland, Weston aninhado no Xvfb ajustou a área cliente de 1024 × 768 para 803 × 521 no passo 191; captura, relatório, vitória e reset passaram. Em Sway headless, alterar a escala de 1 para 2 levou a captura de 480 × 300 a 960 × 600 no passo 191; após mover a janela ao scratchpad, a captura expirou sem publicar arquivo e a restauração preservou o ID até vitória e reset. O roteiro gráfico de CI em Wayland também passou com a notificação de apresentação ativada. Ainda faltam mudança física entre monitores e inspeção visual das proporções extremas.

## Tela cheia sem bordas

O modo foi acrescentado à CLI e à abertura de execução por JSON e MCP. O atalho **F11** alternou entre tela cheia e janela. Os ensaios em Windows com Vulkan e D3D12, Weston em Wayland e Openbox em X11 verificaram a abertura direta, as transições, o tamanho do PPM, o retorno à área cliente de 641 × 480 e a preservação da partida no passo 191 até a vitória e o reset. Também foi acrescentada uma regressão de abertura em tela cheia ao roteiro gráfico Wayland.

## T6-06 · Entregas audiovisuais

Usar a cena de referência como ponto de partida. As entregas 06a–d e 06f têm critérios independentes; 06e só é considerada se 06a demonstrar necessidade. Cada entrega usa cenário, câmera, passo e backend fixos, com comparação visual e medição de quadro e captura. A primeira leitura do problema pode usar as capturas de referência em 768 × 512.

| Entrega | Menor mudança verificável | Aceite |
| --- | --- | --- |
| T6-06a · Feedback de vitória | Um contorno ou marcador no estado de vitória com contraste de forma e luminância. | Presente no 192, ausente no 191 e após reset. Jogador e meta distinguíveis na captura, inclusive pela forma. Nenhuma alteração nos estados do replay. |
| T6-06b · Sombras | Ajustar a contribuição da meta para a sombra de contato e verificar a leitura da barreira. | Comparar regiões do piso no início, contato e passagem. Medir captura e quadro com poucas instâncias e com uma cena de referência maior. Só migrar técnica se a aproximação impedir o resultado. |
| T6-06c · Iluminação | Definir intensidade ou posição da luz principal para melhorar contraste na abertura. | Capturas pareadas mostram a abertura e o contorno da barreira sem perder a leitura da meta. Referência compatível em Orbit e Pair. Medir custo por quadro. |
| T6-06d · Materiais | Expor o mínimo de propriedades necessárias para distinguir jogador, barreira e meta. | A cena de referência e as cenas antigas carregam com os padrões esperados. Comparar regiões de material, bytes de recursos e custo da alteração. |
| T6-06e · Animação e efeitos | Acrescentar movimento breve ao feedback se a versão estática tiver uma lacuna observável. | Duração e pose verificáveis a um passo conhecido. Pausa e reset terminam o efeito de forma previsível. Medir tempo de atualização e renderização. |
| T6-06f · Áudio | Emitir um sinal de vitória a partir da transição lógica, com dispositivo ou saída de áudio de teste. | Silêncio no 191, um disparo no 192, silêncio em quadros repetidos e um novo disparo na rodada seguinte. Testar pausa, reset e dispositivo indisponível. Medir latência e processamento. |

A T6-06a acrescentou um losango rosa claro sobre o jogador roxo na vitória. A regressão MCP com D3D12 encontrou pixels do losango no passo 192 e confirmou a ausência no 191. A captura após o reset coincidiu com a inicial. O roteiro preservou as posições, os passos e o reinício. A distinção estática de forma e luminância foi suficiente nesse ensaio. A T6-06e ficou condicionada a uma lacuna observável.

A T6-06b retirou a contribuição do marcador da meta para a sombra de contato. As capturas D3D12 de início, contato e passagem mostraram uma região mais clara de piso ao lado da meta. As amostras da barreira e da passagem mantiveram os mesmos valores. A regressão MCP passou a conferir o piso nesses três pontos do roteiro. A coleta exploratória incluiu três execuções de 24 quadros com a cena do jogo e uma cena de 32 objetos, com desenho, cópia e leitura separados. As amostras variaram entre execuções. A coleta serviu para comparar o caminho do quadro e da captura.

A T6-06c acrescentou iluminação de preenchimento concentrada na abertura da barreira. O piso da passagem ficou mais claro nas capturas de início, contato e passagem em D3D12. As amostras da barreira e da meta permaneceram estáveis. Orbit e Pair produziram capturas idênticas às anteriores no mesmo backend. A coleta de quadro e captura foi repetida com a cena da partida e a carga de 32 objetos.

A T6-06d permitiu escolher painel, barreira ou meta por objeto na CLI e na sessão MCP. O ensaio D3D12 distinguiu as amostras azul e verde e verificou que a configuração foi preservada no relatório da cena. O teste confirmou os mesmos 144 bytes de uniformes para dois cubos e zero bytes de malha. A coleta de quadro e captura foi repetida nas duas cargas.

A T6-06f acrescentou um sinal de aproximadamente 250 ms à transição de vitória. A abertura do dispositivo de áudio foi delegada a uma thread. O teste em memória confirmou silêncio no passo 191, um sinal no 192, silêncio em quadros repetidos, cancelamento durante a pausa e um novo sinal após o reset. A ausência de dispositivo também foi testada. Em Linux, uma saída ALSA de teste registrou PCM pela rota normal da sessão. As três execuções confirmaram silêncio antes da vitória e mediram o intervalo entre o comando do passo 192 e o primeiro PCM não nulo. A latência até a saída física e o custo no dispositivo ficaram pendentes.

## T6-08 · Observabilidade da captura

A coleta local investigou se o trabalho de CPU após a leitura justificava mudar a rota de captura. Foram usadas três execuções D3D12 de 24 quadros com captura no último, em 768 × 512. O ensaio comparou a cena da partida e uma cena de 32 objetos com a mesma câmera. A segunda cena acrescentou 29 cubos à cena de referência e foi executada pela CLI de cenas.

A coleta usou os eventos existentes `pass_ns` e `copy_ns` para distinguir desenho e cópia na GPU. Os eventos `readback_wait`, `convert` e `publish` separaram a espera, a conversão RGB e a publicação na CPU. A conversão foi a maior etapa de CPU nas capturas de depuração ensaiadas. O resultado motivou manter uma comparação em modo release e em hardware de referência antes de propor uma otimização da engine.

Para repetir a coleta, use `CRYLESS_STAGE_PROFILE=1` e `CRYLESS_GPU_TIMESTAMPS=1` e execute `cryless game play --backend dx12 --frames 24 --capture ARQUIVO.ppm` com um arquivo novo por repetição. As amostras de cópia dependeram do suporte a timestamps do dispositivo.

## T6-05 e T6-07 · Ensaio experimental para agentes

A T6-05 calibrou o procedimento com It Was Right There. A T6-07 repetiu o procedimento em uma segunda cena. O agente recebeu o relato e a revisão defeituosa, e a entrada de avaliação ficou em uma cópia separada. Em ambas as rodadas, o avaliador reaplicou o teste e o patch separadamente e confirmou a falha antes da correção e a passagem depois. Os [resultados e limites](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/validacao/ensaios-com-agentes.md) ficaram registrados junto ao protocolo.
