# T5 Nightly · Otimização e estabilidade do marco jogável

A T5 Nightly continua a [T5](T5.md) na branch do jogo. O objetivo é reduzir trabalho gráfico e corrigir defeitos reproduzíveis antes de ampliar os contratos de resolução e apresentação. A referência é [It Was Right There](games/it-was-right-there/VALIDACAO.md). O ponto de comparação inicial é `e909287`. Registrar a revisão exata do código e do lockfile em cada ensaio.

Nightly é o nome da etapa de desenvolvimento. A primeira rodada usa Rust estável e o mesmo conjunto de dependências da T5. A resolução padrão continua 768 × 512. Resolução configurável, DPI, redimensionamento em execução e os incrementos audiovisuais continuam no [plano da T6](T6.md). A calibração de agentes segue experimental.

As tarefas podem ser preparadas enquanto chegam os relatórios externos. A execução local da Nightly e o fechamento da validação externa são marcos distintos. O [PR #3](https://github.com/levy3497/Cry-Less-Engine/pull/3) é a base em revisão. O planejamento preserva a integração pela `main` protegida.

## Evidência que orienta a ordem

| Evidência | Implicação |
| --- | --- |
| T5-22 mediu custo adicional de captura em Windows Vulkan e D3D12. Os tempos incluíam inicialização, apresentação, desenho, leitura e gravação. | Separar os estágios em `release` antes de estimar ganho. [Bancada T5-22](T5.md#t5-22--custo-de-desenho-e-captura) |
| Na base inicial, `Renderer::draw` desenha a cena uma vez por destino. Quando há captura, desenha também em uma textura auxiliar e lê os pixels dela. | A cópia da superfície é a primeira variante de captura. Ela pode eliminar um passe de desenho, um clear de profundidade e cerca de 1,5 MiB lógicos de cor auxiliar por captura no padrão. Leitura, conversão e gravação continuam. [Renderizador atual](../src/render/mod.rs#L587) |
| Uma prova isolada copiou a superfície em Windows com AMD integrada, em Vulkan e D3D12. Usou padrões RGBA e BGRA e conferiu pixels nas bordas. | Cada superfície precisa anunciar `COPY_SRC`. A prova cobre capacidade e leitura. O ganho e a equivalência visual da Cry Less exigem A/B. |
| Na base inicial `e909287`, a captura já é publicada por arquivo temporário e o renderizador evita reescritas de dados estáticos. O SDK registrava o estado no 191, mas a coleção de referência tinha imagens de início, contato, passagem, vitória e reset. | Preservar os comportamentos existentes e completar o oráculo gráfico com o PPM do 191. [Teste do SDK](../tools/mcp/test.mjs) · [Recuperação de captura](RENDERING.md#recuperação-de-desenho-e-captura) |
| A bancada local anterior e a CI Linux com Vulkan por software têm condições diferentes. | Usar a CI para regressão. Verificar compatibilidade e desempenho em hardware físico de cada fabricante antes de alegar cobertura. [Validação T5](T5.md#gpu-e-memória-com-pouca-folga-no-windows) |

## Fila de execução

### T5N-01 · Linha de base em release

**Dependência:** base T5 identificada. **Escopo:** bancada e relatório de referência.

Compilar com `cargo build --release --locked`. Rodar Orbit, Pair, T4.2 e a partida comandada. Medir carga de 512 e 32.768 triângulos com o mesmo cenário, área, backend e modo de apresentação. Separar inicialização, quadros em regime sem captura, captura isolada, capturas repetidas e parada. Usar os coletores existentes quando cobrirem a carga. A bancada de sessão que reinicia a execução serve para o custo ponta a ponta. Medir quadros de uma execução contínua para estudar cadência.

**Aceite:** guardar comandos, revisão, backend efetivo, tipo de GPU, tamanho da amostra, mediana, P95, dispersão e limites do método. Repetir a própria referência para estimar a variação. Definir o limite de regressão por métrica antes de comparar a variante.

### T5N-02 · Medições por estágio

**Dependência:** T5N-01. **Escopo provável:** renderizador e bancada, em um incremento isolado.

Medir aquisição, preparação, envio, espera pela leitura, conversão e publicação. Quando o adaptador oferecer `TIMESTAMP_QUERY`, medir os dois passes na GPU sem inserir espera síncrona para cada quadro. Medir duração GPU da cópia quando houver capacidade apropriada. Registrar CPU e GPU separadamente, com identificação do quadro. Manter a saída pública da CLI, sessão e MCP compatível.

**Aceite:** demonstrar que os dois passes foram identificados em uma captura e que o caminho sem captura mantém um passe. Indicar métricas indisponíveis como tal. Comparar instrumento ligado e desligado para medir a interferência.

### T5N-03 · Correções da captura atual

**Dependência:** T5N-01 para os oráculos. Pode avançar em paralelo com T5N-02 quando as mudanças forem independentes. **Escopo:** um defeito por correção.

Fechar primeiro a lacuna do PPM no 191. Reproduzir separadamente expiração entre escrita e publicação, respostas tardias, solicitação após fechamento e falhas de destino. O prazo atual é cooperativo. Testar apenas as garantias que o código pode cumprir e separar atraso injetado de falha observada em uso real. Se a reprodução confirmar defeito, adicionar o menor teste que falhe na base e passe com a correção. Riscos sem reprodução permanecem registrados.

**Aceite:** falha recuperável de captura deixa a partida utilizável, preserva o arquivo anterior e evita publicação parcial. A execução encerrada produz diagnóstico terminal uma vez. No 191 a partida continua em andamento, no 192 vence e no reset volta ao passo 0. O estado consultado antes e depois da captura coincide.

**Controle 1:** linha de base repetida, PPMs do 191, 192 e reset disponíveis, e capacidade de atribuir tempo a cada etapa coberta em pelo menos um ambiente.

### T5N-04 · Experimento de cópia direta da superfície

**Dependência:** T5N-01 e T5N-02. Executar depois das correções pertinentes de T5N-03. **Escopo provável:** configuração da superfície, captura no renderizador e testes gráficos.

Quando a superfície anunciar `COPY_SRC`, comparar a variante que copia a imagem desenhada antes de apresentar com o segundo passe atual. Manter o caminho atual para superfícies sem o uso e para comparação forçada na bancada. Medir também a variante com `COPY_SRC` habilitado e sem pedidos de captura, pois a configuração pode mudar o comportamento da superfície.

**Aceite:** no mesmo backend e na mesma pose, comparar dimensões, conteúdo PPM, orientação e canais RGBA/BGRA. Explicar qualquer diferença e exigir os oráculos do jogo. O fallback forçado passa com o mesmo contrato. Adotar a variante somente se a redução no custo de captura superar a variação pareada da referência e o quadro comum respeitar o limite de regressão definido em T5N-01. Se o resultado for inconclusivo, manter o segundo passe e registrar a comparação.

### T5N-05 · Uma otimização do gargalo demonstrado

**Dependência:** T5N-02 e resultado de T5N-04. **Escopo:** um experimento de cada vez, condicionado ao perfil.

Se o custo dominante permanecer no desenho comum, comparar primeiro a sombra do piso ou agrupamento de instâncias, de acordo com o que a carga demonstrar. Se dominar espera ou pressão de memória na captura, testar reuso limitado de staging ou uma mudança localizada na sincronização. Se dominar a partida fria, medir criação de dispositivo, pipeline e primeiro quadro antes de propor cache.

**Aceite:** medir uma variante isolada acima da variação da base. Conferir imagem, replay, resposta a falhas, duração do quadro e memória após encerrar. Encerrar o item como adiado quando o custo dominante não justificar outra mudança.

**Controle 2:** cada alteração candidata tem reprodução, comparação A/B e caminho de retorno. A execução padrão passa as regressões no Windows e na CI disponível em Linux.

### T5N-06 · Matriz de compatibilidade e pressão de memória

**Dependência:** testar a base a partir de T5N-01 e repetir as células afetadas usando a candidata de T5N-04/05. **Escopo:** verificação, sem ampliar a API pública para escolher GPU.

Separar Windows Vulkan e D3D12, e Linux Vulkan Wayland e X11. Verificar AMD, Intel e NVIDIA quando houver GPU física disponível. Confirmar fabricante, adaptador e backend escolhidos, inclusive em máquinas híbridas. Na candidata, cobrir captura direta e fallback onde aplicável. Medir RAM do processo, bytes lógicos de recursos e contadores de memória gráfica como métricas diferentes. Anotar pressão observada e a frequência das amostras.

**Aceite:** cada célula apresenta revisão e resultado de Orbit, Pair, partida, captura e reabertura da sessão. Software, virtualização e hardware físico têm registros distintos. Células indisponíveis permanecem pendentes com motivo. Os [relatórios externos da T5](T5_TESTADORES.md) continuam necessários para fechar a validação complementar.

### T5N-07 · Fechamento e passagem para T6

**Dependência:** controles 1 e 2 e matriz disponível. **Escopo:** evidência e decisão.

Consolidar a comparação, correções comprovadas, variantes descartadas e lacunas. Registrar separadamente a conclusão do trabalho local e os relatórios externos de GPU, VRAM e pressão de memória. T6-01 repete os oráculos na revisão candidata à integração e reaproveita a instrumentação da Nightly.

**Aceite:** publicar a decisão somente pelo fluxo autorizado. A base escolhida mantém o comportamento da T5, rastreia quais ganhos foram medidos e identifica as células ainda pendentes. A progressão da T6 segue condicionada ao fechamento da validação externa.

## Protocolo de decisão

- Alternar pelo menos cinco pares de referência e candidata por condição escolhida. Em regime, começar com 120 quadros de aquecimento e medir centenas de quadros por execução. Registrar o tamanho real de cada série. Repetir se ruído ou sincronização obscurecerem a diferença.
- Usar como oráculo Orbit, Pair, T4.2 e o jogo em 191, 192 e reset. Comparar capturas no mesmo backend. Entre drivers e backends, usar dimensões, enquadramento e regiões de referência com tolerâncias definidas antes da rodada.
- Rodar build com lockfile, formatação, Clippy, suítes Rust e Node, SDK sem janela e regressões gráficas nos alvos disponíveis. Conferir publicação de PPM, estado após falha e retomada por novo início. [Comandos de validação](games/it-was-right-there/VALIDACAO.md#comandos)
- Manter dados pessoais e detalhes de máquinas particulares fora de material público. Uma variante é candidata a integração quando preserva o contrato, controla o risco de regressão e demonstra benefício repetível para a carga que motivou o trabalho. [Protocolo de benchmarks](BENCHMARKS.md#protocolo)
