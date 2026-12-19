# Plano de implementação: Cry Less Engine

## Estado atual

**Fechamento do marco jogável da T5 e planejamento da T6.** T5-10 a T5-17 têm evidências na branch do jogo. O [PR #3](https://github.com/levy3497/Cry-Less-Engine/pull/3) está aberto para revisão. As investigações e decisões de [T5-18 a T5-23](../docs/T5.md#t5-18--malha-indexada-e-uvs) foram registradas. A validação complementar em hardware adicional ainda está no [checklist](todo.md#fase-5--capacidades-de-jogo). A T6 fica em planejamento até o fechamento das pendências da T5.

| Área | Situação observada |
| --- | --- |
| Repositório | Público, MIT, `main` protegida e branch do jogo em revisão |
| Linguagem | Rust |
| Plataformas-alvo | Windows e Linux |
| Diferencial central | Execuções reproduzíveis, observáveis e comparáveis para pessoas, agentes e CI |
| Código executável | CLI com diagnóstico e cena 3D Orbit. Modelo de cena editável por JSON e inspeção sem GPU. Projetos mínimos e sessões locais por JSON e MCP |
| Decisões técnicas | winit, wgpu e WGSL aprovados para o MVP. Malhas locais à cena no ADR 0006. ECS, scripting e formatos externos em aberto |
| Benchmarks | [Medições locais da T5](../docs/T5.md) em Windows. Os controles locais e as verificações hospedadas têm escopos separados |
| Roadmap existente | Fundação, renderização e modelo mínimo de cena implementados. CI hospedada validada |

## Próxima etapa · T5 Nightly

A [T5 Nightly](../docs/T5_NIGHTLY.md) estende a T5 com medições, correções e otimizações compatíveis com o marco jogável atual. O [checklist da Nightly](todo.md#t5-nightly--fila-de-execução) mantém as tarefas de implementação. A T6 continua planejada e começa com resolução configurável quando as pendências da T5 forem fechadas.

| Ordem | Entrega | Dependência e decisão |
| --- | --- | --- |
| T5N-01 e T5N-02 | Linha de base em release e medição por fase | Fixar carga, dispersão e critérios de comparação antes de mudar o caminho de renderização. |
| T5N-03 | Lacunas e correções da captura | Reproduzir os defeitos, completar as imagens de referência e testar cada correção isoladamente. |
| T5N-04 | Cópia direta com fallback | Comparar com o segundo passe e adotar somente com paridade visual e ganho medido. |
| T5N-05 | Otimização seguinte condicionada ao perfil | Escolher uma intervenção estreita ou adiar se o custo observado não justificar mudança. |
| T5N-06 e T5N-07 | Compatibilidade, memória e fechamento | Rodar a matriz disponível na base e na variante, guardar lacunas externas e indicar a revisão de referência para T6-01. |

## Objetivo do primeiro marco

**Escopo confirmado:** demonstrar o ciclo principal em Windows e Linux, abrindo um projeto, criando ou carregando uma cena mínima por interface estruturada, executando-a, consultando estado e diagnósticos e obtendo uma captura. Os [critérios da T0.1](../docs/PROOF_OF_CONCEPT.md) exigem Windows, Wayland nativo e X11 separadamente.

Entregar uma prova de conceito pequena, reproduzível em Windows e Linux, que demonstre o ciclo central da engine: abrir um projeto, criar ou carregar uma cena mínima por uma interface estruturada, executar essa cena, consultar estado e diagnósticos e obter uma captura. O escopo gráfico exato e os limites de desempenho serão definidos por evidência, antes de serem tratados como metas aprovadas.

## Fases e critérios de conclusão

### Fase 0 — Definir o primeiro marco e reduzir incertezas

- Escrever o escopo da prova de conceito, seus não objetivos e critérios observáveis.
- Fazer um protótipo técnico curto para validar janela/renderização nas duas plataformas e comparar apenas as opções necessárias ao primeiro marco.
- Registrar as escolhas iniciais e suas razões em ADRs; manter ECS, scripting e dependências não necessárias como decisões abertas.

**Concluída quando:** o escopo está aprovado, os riscos técnicos principais têm evidência e as decisões indispensáveis estão registradas.

### Fase 1 — Fundação Rust

- Criar workspace mínimo, com módulos/crates justificados pelas fronteiras já demonstradas.
- Estabelecer configuração, erros, logs e instruções de desenvolvimento.
- Automatizar compilação e validação nas plataformas-alvo.

**Concluída quando:** a base compila em Windows e Linux e os comandos e resultados podem ser reproduzidos por contribuidores.

### Fase 2 — Cena renderizada mínima

- Implementar janela, ciclo de execução, câmera e geometria/material básicos.
- Expor logs e métricas essenciais para inspeção.

**Concluída quando:** a mesma cena mínima abre e renderiza nas plataformas-alvo, com diagnóstico de falhas útil.

### Fase 3 — Runtime e cenas

- Implementar o menor modelo útil de cena, entidades/componentes e atualização do jogo.
- Manter as ferramentas de desenvolvimento separáveis do runtime.

**Concluída quando:** o runtime executa uma cena sem depender de um editor visual.

### Fase 4 — Operação estruturada por agentes

O [plano da T4.1](../docs/superpowers/plans/2026-12-18-t4-session.md) descreve a sessão local. O [adaptador MCP](../docs/MCP.md) expõe as mesmas operações que a CLI. O [roteiro T4.2](../docs/PROOF_OF_CONCEPT.md) preserva as evidências localmente.

- Criar CLI/API documentada para configurar, executar e inspecionar um projeto.
- Validar entradas e retornar estado e erros em formato legível por máquina.

**Concluída quando:** um agente consegue realizar o ciclo da prova de conceito sem editar arquivos internos manualmente.

### Fase 5 — Capacidades de jogo

Ver o [plano priorizado para o próximo agente](#t5--plano-para-o-próximo-agente).

Adicionar assets, física, animação, áudio, iluminação e scripting conforme necessidades demonstradas e decisões registradas.

**Concluída quando:** um jogo pequeno usa o núcleo aprovado sem depender de funcionalidades ainda não priorizadas.

### Fase 6 — Evolução audiovisual e eficiência verificável

Avaliar resolução, redimensionamento, sombras, efeitos visuais e áudio em casos de uso registrados no [roadmap](../docs/ROADMAP.md#fase-6--evolução-audiovisual-e-eficiência-verificável). Definir método reproduzível de profiling e benchmarks e acompanhar memória, CPU e GPU.

**Concluída quando:** os critérios priorizados têm regressões adequadas e os resultados podem ser repetidos e comparados em ambiente documentado.

#### Sequência proposta para a T6

A resolução é a primeira prioridade de implementação. O tamanho de 768 × 512 está fixado na CLI e na sessão, e o shader assume uma proporção de 3:2. A mudança cruza janela, projeção, superfície, profundidade, leitura da GPU e relatório. Preserve a configuração atual como padrão de compatibilidade durante a transição. A qualidade audiovisual entra em entregas verticais, usando o jogo para observar um problema de cada vez.

O [plano técnico da T6](../docs/T6.md) detalha o contrato de abertura, a matriz de aceite, o ciclo de tamanho e DPI, as mudanças audiovisuais e os critérios de profiling. Os itens abaixo mantêm a ordem de integração e o acompanhamento por ID.

| Tarefa | Dependências | Escopo e verificação futura |
| --- | --- | --- |
| T6-01 · Preparar a referência · S | Fechamento das pendências da T5 e resultado da T5 Nightly | Rodar Orbit, Pair, T4.2 e o roteiro do jogo na base escolhida, registrar dimensões de referência e oráculos de 191, 192 e reset. Reusar o método de medição da Nightly. |
| T6-02 · Parametrizar projeção e leitura do framebuffer · M | T6-01 | Preservar o padrão atual. Usar a proporção do destino na projeção e preparar leitura com alinhamento de bytes por linha. Testar proporções distintas e uma largura que exija preenchimento de linha. O PPM mantém dimensões e pixels úteis compatíveis com a imagem. |
| T6-03 · Expor resolução inicial · M | T6-02 | Validar largura e altura antes de aplicar a configuração. Expor a mesma configuração pelas rotas CLI e sessão/MCP, reportar o tamanho efetivo e testar o padrão, resoluções alternativas e solicitações inválidas. Captura e janela usam dimensões coerentes. |
| T6-04 · Redimensionar durante a execução · M | T6-03 | Tratar alterações de tamanho físico e DPI. Em minimização ou dimensão zero, suspender a apresentação e retomar ao restaurar. Verificar capturas antes e depois, estabilidade do enquadramento e ausência de avanço comandado durante redimensionamento ou captura. Rodar matriz Windows Vulkan/D3D12, Wayland e X11 quando disponíveis. |
| T6-05 · Calibrar a investigação de regressões · S | T6-01 | Rodar o caso público do [protocolo](../docs/AGENT_VALIDATION.md#dois-tipos-de-caso) e verificar base, defeito e correção. Usar o fluxo atual como referência. Esta calibração pode andar separadamente, sem bloquear resolução ou dirigir a escolha de um framework. |
| T6-06 · Comparar qualidade e custo visual · S por ensaio | T6-04 e triagem T5-21 | Selecionar um problema observável por entrega, como leitura da barreira, qualidade da sombra, resposta de um material ou feedback visual. Comparar capturas da mesma cena e passo e registrar custo no mesmo perfil. Propor som em entrega própria, com eventos, pausa e reinício verificáveis. |
| T6-07 · Avaliar um caso desconhecido · M | T6-05 e caso independente com oráculo | Rodar o [ensaio cego](../docs/AGENT_VALIDATION.md#procedimento) e verificar a correção em cópias limpas. Se o teste revelar uma lacuna da engine, propor a menor capacidade capaz de resolvê-la e repetir com casos equivalentes. |
| T6-08 · Isolar o custo dominante · S por ensaio | Linha de base e custo reproduzível | Reaplicar as medições da Nightly às resoluções e aos recursos da T6. Testar uma variante por vez quando a carga exceder o orçamento e conferir equivalência de imagem e estado. |

**Controle de apresentação.** Após T6-04, validar que dimensões, enquadramento e captura concordam nas rotas testadas e que o roteiro lógico continua equivalente. Registrar lacunas de backend, DPI e ambiente.

**Controle de autonomia.** Após T6-07, comparar tempo até a reprodução, tempo até a correção, chamadas, intervenções e custo de runtime entre rodadas equivalentes. Um resultado da calibração serve para validar o procedimento. O caso desconhecido avalia a autonomia dentro do escopo do ensaio.

### Fase 7 — Validação generalista

Validar gêneros diferentes, incluindo os cenários voxel, plataforma 3D e personagens animados previstos na documentação.

**Concluída quando:** os cenários compartilham o núcleo sem adaptações arquiteturais específicas para cada um.

## Ordem de execução

A sequência detalhada e os critérios das próximas tarefas estão em [todo.md](todo.md). Alterar a direção técnica ou o escopo do primeiro marco deve atualizar este plano e, quando for uma decisão arquitetural, o ADR correspondente.

## Premissas e limites

- A documentação atual contém propostas; ela não prova que uma funcionalidade existe.
- Não foram definidos prazos nem metas numéricas de desempenho.
- Escolhas de bibliotecas devem ser pesquisadas no momento da tarefa e justificadas por manutenção, licença, portabilidade, desempenho e custo de substituição.
- A [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616) validou a compilação nativa em Windows e Linux e os testes gráficos em Wayland e X11.

## T5 — Plano para o próximo agente

**Segundo controle concluído em 18/12/2026.** T5-04 a T5-06 passaram no Windows e em Debian virtualizado com executáveis Linux compilados de forma cruzada. [Evidências e limites](../docs/T5.md#controle-de-consultas-e-diagnósticos). O [controle intermediário de estabilização T1–T5](#controle-de-estabilização-t1t5) antecede T5-07 a T5-09. Ver [diagnóstico](#diagnóstico-do-segundo-controle).

**Controle de 18/12/2026** — P0 verificado em Windows e check cruzado Linux. A recomendação daquele controle foi começar em T5-04. Veja [diagnóstico](#diagnóstico-do-primeiro-controle), [resultados](../docs/T5.md#controle-p0) e [ADR 0007](../docs/adr/0007-scene-replay.md). Preservamos abaixo a orientação original e o procedimento de reprodução.

**Primeira entrega recomendada originalmente** — executar T5-01 a T5-03. O objetivo é garantir que um agente consiga continuar uma edição após consultar o estado. As demais frentes orientam entregas posteriores. O [checklist](todo.md#t5--fila-de-execução) registra o andamento.

### Como decidir a prioridade

- **P0 · imediata** — perda de continuidade já reproduzida e testes que delimitam a correção. Bloqueia ampliar o contrato de cena.
- **P1 · alta** — risco operacional, evidência de plataforma em falta ou capacidade necessária ao jogo proposto. A ordem segue as dependências. T5-06 pode começar com a reprodução atual e T5-09 pode ser definida desde já.
- **P2 · condicional** — antecipar se o cenário ou uma medição provar que a capacidade é indispensável. Não confundir investigar com aprovar uma implementação.
- **P3 · posterior** — experimentar somente após identificar um gargalo ou requisito específico. Um defeito com perda de dados descoberto em qualquer frente volta para P0.

### Evidências e perguntas em aberto

1. **Falha reproduzida na CLI.** Copiar em memória [pyramids.json](../examples/scenes/pyramids.json). Substituir as faces da primeira malha por 500 repetições de `[[0.1,0.2,0.3],[1.1,0.2,0.3],[0.1,1.2,0.3]]`. Serializar em JSON compacto UTF-8. Enviar a `cryless scene --stdin --inspect`. Reenviar pelo mesmo comando `{"schema":1,"state":<data.state>}`, também compacto. Na árvore local, a entrada de 22.375 bytes retornou sucesso e a segunda de 92.949 bytes saiu com código 2 e `input_limit`. O teto é 65.536 bytes. Os tamanhos dependem do serializador. A regressão deve verificar o comportamento e a equivalência do estado.
2. **Causa a isolar.** Rastrear a conversão de f32 em `serde_json::Value`, a geração de decimais e a recodificação pelo cliente. Comparar serialização tipada com representação intermediária e testar o crescimento causado pelas operações. Uma representação menor para esse exemplo não prova fechamento para qualquer documento. Definir qual serialização e qual envelope têm garantia de reenvio. Distinguir o estado sem edições do espaço adicional exigido por `ops`. Avaliar uma rota explícita de continuação se necessário. Preservar precisão, compatibilidade e limites de memória.
3. **Carga aceita, custo ainda desconhecido.** A inspeção aceitou 32 referências à mesma definição de 1.024 faces em 30.225 bytes. Isso representa 32.768 triângulos lógicos por passe por multiplicação. É um caso de teste, sem medição de GPU. Os dados de [T5 Inicial](../docs/T5.md) medem outras cargas. Crescimento de memória, travamentos e gargalos são hipóteses.
4. **Cenário escolhido.** Em It Was Right There, um cubo contorna uma barreira e vence quando toda a sua base entra na meta. O agente deve conseguir repetir entradas e consultar o resultado. O [design do jogo](../docs/games/it-was-right-there/DESIGN.md) define o mapa, a simulação e o reinício.

### Orientação de execução

Conferir `git status -sb`, `git diff` e arquivos novos antes de editar. A T5 Inicial está na árvore local sobre `81424ed`. Usar apenas o HEAD perderia o contexto da entrega. Preservar as alterações existentes. Ler [ADRs](../docs/adr/README.md), [cenas](../docs/SCENES.md), [MCP](../docs/MCP.md), [requisitos](../docs/REQUIREMENTS.md) e [roadmap](../docs/ROADMAP.md). Confrontar os estudos locais de wgpu e Bevy com código e medições antes de adotar recomendações.

Os IDs abaixo são de planejamento. Cada item indica dependências, área provável e teste de aceite. S indica até dois arquivos principais e M indica três a cinco. Dividir novamente se a investigação revelar mais de uma alteração independente. Revisar a ordem nos pontos de controle do checklist.

### Integridade da edição

**T5-01 · P0 · Reproduzir a perda de edição**

Uma cena aceita pode ficar impossível de reenviar. Adicionar teste de processo que mede os bytes, consulta, reenvia sem operações e compara o estado tipado. Confirmar a falha anterior e conservar o caso como regressão.

Sem dependências · S · `tests/cli.rs`

**T5-02 · P0 · Garantir estado reutilizável**

A continuidade da edição é um contrato central da CLI. Fazer o caso 01 passar e repetir dez ciclos com e sem edição. Testar f32 pequenos, expoentes e limites de tamanho. Para estados que não cabem, oferecer recuperação documentada sem truncar, arredondar arbitrariamente ou publicar resultado parcial.

Dependências 01 · M · `src/runtime.rs`, `src/scene/mod.rs`, `tests/cli.rs`, `docs/SCENES.md`

**T5-03 · P0 · Conferir os limites em cada transporte**

A CLI lê até EOF, Rust lê linhas e o SDK reconstrói o JSON antes de medir. Um teste na CLI não cobre os outros caminhos. Testar 65.535, 65.536 e 65.537 bytes no ponto de medição de cada contrato, LF e CRLF na sessão. Distinguir rejeição do SDK de erro Rust. Após falha, enviar pedido válido, conferir correlação quando houver ID legível e estado intacto.

Dependências 01 · M · `tests/session.rs`, `tools/mcp/test.mjs`, `docs/MCP.md`

### Operação por agentes e plataformas

**T5-04 · P1 · Consultar uma execução sem retransmitir geometria**

run.state inclui a cena e o adaptador entrega texto e conteúdo estruturado. Consultas frequentes podem repetir todas as posições. Manter a consulta completa compatível. Testar uma consulta resumida de quadro, IDs, estado e referências, sem triângulos brutos. Medir bytes por resposta em 1 e 500 faces, tanto no JSON interno como no SDK.

Dependências 03 · M · `src/session/mod.rs`, `tools/mcp/server.mjs`, `tools/mcp/test.mjs`, `docs/MCP.md`

**T5-05 · P1 · Preservar a causa de erros**

O histórico atual reduz erros a mensagem e código, perdendo detalhes úteis para correção. Comparar resposta e histórico após face inválida, ID ausente e falha de arquivo. Preservar os campos disponíveis de etapa, asset e índice, sem caminhos privados. Verificar descarte do mais antigo ao inserir o 129º evento e correlação.

Dependências 03 · M · `src/session/mod.rs`, `tests/session.rs`, `docs/MCP.md`

**T5-06 · P1 · Fechar a validação de plataforma**

O novo shader e o reinício ainda não foram executados em Linux nesta entrega. Executar Rust e SDK em Linux nativo e os jobs Weston e Xvfb. Conferir display efetivo, pixels, parada e reinício. Repetir Windows Vulkan e D3D12. Registrar falhas por ambiente e manter aberta qualquer rota indisponível.

Dependências 02, 03 · M · `ci/display.sh`, `.github/workflows/ci.yml`, `docs/T5.md`

### Controle de estabilização T1–T5

Este controle cobre os oito achados da auditoria antes das medições e da edição em sessão. Mantém os IDs originais da T5.

1. **T1 e T4.** Verificar stdout e stderr fechados sem panic, sintaxe inválida da sessão com erro estruturado e a continuação após pedidos inválidos.
2. **T2.** Tratar Y = −1 como piso opaco visto de cima. Verificar cubo enterrado, acima e cruzando o plano, além do horizonte. Preservar capturas de Orbit e Pair. Definir a regra de colisão do jogo em T5-09 e validá-la em T5-15.
3. **T3 e T5.** Exigir registros nomeados, aplicar limites após conversão para f32 e testar os lados das fronteiras nos transportes. Verificar as três permutações cíclicas da face fina e a orientação das inversas, mantendo a rejeição de degeneradas e a normal finita.
4. **T4 e T5.** Consultar a cena parada, exigir a revisão esperada para liberar e confirmar que a repetição de uma liberação não altera a substituta. Conferir o diagnóstico de IDs ausentes e faces compactadas com erros, incluindo recuperação no próximo pedido.
5. **Plataforma e riscos.** Repetir os testes no Windows e no Linux disponível. Verificar o adaptador em Vulkan e D3D12 no Windows. Registrar o prazo e o cancelamento no MCP e reservar falhas nativas de dispositivo e captura para T5-08.

**Controle concluído.** As regressões passaram no Windows e no Debian virtualizado. T5-07 e T5-08 foram executadas em seguida. A T5-09 definiu [It Was Right There](../docs/games/it-was-right-there/README.md). T5-10 e T5-12 abrem as próximas frentes de implementação. A revisão da cena passa a ser pré-requisito do contrato de edição de T5-10 e T5-11. Resultados e limites constam no [controle](../docs/T5.md#estabilização-t1t5).

### Custo, falhas e cenário

**T5-07 · P1 · Medir custo de referências e ciclos de carga**

Limitar definições não limita da mesma maneira o trabalho por instância. A medição atual de alocações cobre somente a leitura. Comparar 1, 8 e 32 objetos com uma malha compartilhada, cópias por ID e definições sem uso. Fazer séries de 1, 10 e 100 ciclos de criar, iniciar, parar e liberar. Medir tempos, bytes, chamadas de desenho, RAM entre ciclos e VRAM quando disponível. Separar aquecimento de tendência persistente.

Dependências 01 · S · `tools/t5`, `docs/T5.md`

**Resultado T5-07.** A carga sem janela e as séries gráficas estão registradas no [controle](../docs/T5.md#t5-07--referências-e-ciclos-de-carga). Extras sem referência custaram processamento na carga, enquanto as malhas compartilhadas reduziram o upload. As séries longas encontraram retenção após a liberação, sem aumento sustentado entre os ciclos 10 e 100. Manter a medição como referência para T5-13.

**T5-08 · P1 · Testar falhas durante desenho e captura**

Na linha de base, a superfície transitória podia encerrar a execução e as esperas de captura tinham prazos separados. Simular timeout, fechamento, falha de mapa e perda do dispositivo. Verificar um resultado por pedido, ausência de PPM parcial e reinício limpo. Exercitar atraso, prazo terminal do filho no MCP, código de saída de I/O e identidade de execução após reconectar. Distinguir timeout do cliente de falha terminal da engine.

Dependências 03 · M · `src/render/mod.rs`, `src/session/live.rs`, `tests/session.rs`, `docs/RENDERING.md`

**Resultado T5-08.** Passaram as injeções de superfície, captura, arquivo e transporte, além de sessão e SDK com janela no Windows e no Debian virtualizado. Permanecem sem ensaio direto a perda física de dispositivo e o bloqueio real de driver. Ver [evidência](../docs/T5.md#t5-08--falhas-em-desenho-captura-e-transporte) e [ADR 0010](../docs/adr/0010-run-recovery.md).

**T5-09 · P1 · Definir o primeiro jogo de validação**

O critério da fase é um jogo 3D pequeno. Sem um cenário, a lista de subsistemas cresce sem critério de corte. Escolher uma ação controlável, obstáculo, objetivo, condição de término e reinício. Escrever uma sequência de comandos e resultados observáveis. Mapear apenas dependências necessárias e registrar alternativas adiadas.

Sem dependências · S · [planejamento de It Was Right There](../docs/games/it-was-right-there/README.md)

**Resultado T5-09.** O JSON foi inspecionado no esquema atual e o roteiro foi conferido em uma grade de 1/16. A vitória está prevista no passo 192. A simulação executável é parte da T5-12 a T5-17.

### Edição de sessão

**T5-10 · P1 · Editar a cena parada de forma atômica**

Hoje trocar uma cena exige liberar a anterior. Se a nova falhar, a sessão já perdeu a antiga. Reutilizar validação em lote na sessão parada. Testar edição válida, falha na última operação, referência ausente e pedido durante execução. A falha precisa preservar a cena anterior e permitir novo início.

Dependências 02, 03 · M · `src/runtime.rs`, `src/session/mod.rs`, `tests/session.rs`, `docs/SCENES.md`

**T5-11 · P1 · Expor edição e recuperação pelo MCP**

A capacidade só fica operacional para o agente quando o SDK também a expõe. Criar, editar, provocar erro, consultar e reiniciar sem reenviar a malha. Testar duas referências, depois uma e zero. Conferir a política de retenção do ADR 0006.

Dependências 10 · M · `tools/mcp/server.mjs`, `tools/mcp/test.mjs`, `docs/MCP.md`

### Tempo, desenho e entrada

**T5-12 · P1 · Separar simulação de apresentação**

Orbit usa índice de quadro. Um jogo que use essa cadência para movimento dependerá do monitor e das capturas. Criar ensaio sem GPU com entradas por passo. Comparar o mesmo estado final sob cadências simuladas de 30, 60 e 120 Hz, pausa e atraso longo. Documentar limite de recuperação, tolerância e reinício. Preservar Orbit.

Dependências 09 · M · `src/runtime.rs`, `tests/cli.rs`, `docs/ARCHITECTURE.md`

**T5-13 · P1 · Atualizar apenas objetos alterados**

A otimização atual pressupõe objetos e alvo fixos. Movimento sem nova invalidação deixa dados gráficos antigos. Mover um de dois objetos, mudar alvo e testar reinício. Comparar pixels e contadores com atualização completa. Conferir ausência de reenvio de geometria e de escritas em quadro estático. Tratar mudança de ordem e contagem pela reconstrução se for mais simples.

Dependências 07, 12 · M · `src/render/mod.rs`, `src/runtime.rs`, `src/scene/mod.rs`, `docs/RENDERING.md`

**T5-14 · P1 · Controlar o movimento por entrada reproduzível**

Uma cena em movimento ainda precisa responder ao jogador e ser repetível por automação. Mapear uma ação do jogo a teclado e a uma sequência de teste no runtime. Verificar perda de foco, soltar tecla, pausa e reinício sem movimento residual. Não acoplar o runtime ao SDK.

Dependências 09, 12, 13 · M · `src/scene/mod.rs`, `src/runtime.rs`, `tests/cli.rs`

### Jogo verificável

**T5-15 · P1 · Validar colisão e objetivo do jogo**

Este é o primeiro teste de que o núcleo suporta uma regra de jogo além de desenhar. Implementar o mínimo exigido pelo cenário. Verificar obstáculo, contato na borda, alcance do objetivo, derrota se aplicável e reinício. Repetir a sequência sem janela. Evitar uma biblioteca de física geral sem caso que a exija.

Dependências 14 · M · `src/runtime.rs`, `tests/cli.rs`, `examples/scenes`

**T5-16 · P1 · Executar o jogo por agente**

O agente precisa observar o resultado do jogo por dados, inclusive quando a imagem não basta. Expor ação e estado da partida na sessão. Executar sequência determinística, consultar progresso e resultado, interromper e reiniciar. Uma ação inválida não pode avançar a simulação.

Dependências 11, 15 · M · `src/session/mod.rs`, `tests/session.rs`, `docs/MCP.md`

**T5-17 · P1 · Demonstrar o ciclo completo pelo SDK**

A conclusão da fase exige evidência de jogo utilizável nas plataformas previstas. Rodar o cenário pelo SDK, conferir estado, captura e reinício em Windows, Wayland e X11. Repetir a partida local sem Node. Preservar demonstração T4.2 e registrar pendências antes de avaliar a conclusão da fase.

Dependências 06, 08, 16 · M · `tools/mcp/server.mjs`, `tools/mcp/test.mjs`, `docs/T5.md`

**Execução T5-10 a T5-17.** A edição parada usa revisão esperada e aplica o lote na cópia da cena. O teclado, o replay e o modo comandado usam passos fixos. O roteiro alcançou a vitória no passo 192 e o reset iniciou outra rodada no passo 0. Os comandos por tarefa, capturas e ambientes constam na [validação de It Was Right There](../docs/games/it-was-right-there/VALIDACAO.md#execução).

### Conteúdo e vida útil

**T5-18 · P2 · Comparar malha indexada e UVs**

Triângulos planos repetem vértices. Índices e UVs têm custo próprio e podem ser necessários para conteúdo real. Comparar no mesmo objeto bytes, tempo de carga, normais, costuras de UV e imagem. Incluir índice inválido. Registrar se vale mudar o formato e qual migração preserva o esquema 1.

Dependências 07, 09 · M · `examples/scenes`, `tools/t5`, `docs/T5.md`

**T5-19 · P2 · Planejar persistência e importação de projeto**

Assets inline e IDs locais não resolvem reabertura entre processos nem atualização de arquivos externos. Especificar identidade, versão, raiz autorizada pelo operador, gravação atômica e recuperação. Definir testes de reabertura, arquivo ausente, versão desconhecida e substituição inválida sem perda do último estado válido.

Dependências 02, 10 · M · `docs/SCENES.md`, `docs/MCP.md`, `docs/adr`

**T5-20 · P2 · Reavaliar descarregamento individual**

A cena retém a definição sem consumidores. Liberar cedo demais compromete edição e reinício. Comparar retenção por cena com liberação explícita. Descrever o que ocorre com dois usuários, último usuário, reuso de ID, versão antiga em voo e falha de recarga. Exigir evidência de custo ou fluxo bloqueado antes de mudar a política.

Dependências 07, 10 · S · `docs/adr/0006-scene-meshes.md`, `docs/MEMORY_BUDGET.md`

### Expansões condicionais

**T5-21 · P2 · Priorizar apresentação e som pelo jogo**

Sombra aproximada, material único e ausência de áudio podem afetar a leitura do jogo em graus diferentes. Escolher o primeiro problema visível ou audível do cenário. Separar iluminação e materiais, animação e áudio em entregas próprias. Para cada uma definir cena de teste, resultado observável e orçamento a medir.

Dependências 09 · M · `docs/ANIMATION.md`, `docs/RENDERING.md`, `docs/ROADMAP.md`

**T5-22 · P3 · Reavaliar custo de desenho e captura**

Compartilhar posições não agrupa desenhos. Capturar ainda repete o passe. Falta demonstrar qual trabalho domina. Se houver gargalo, isolar uma variante por ensaio entre instancing, culling, sombra e cópia da superfície. Medir CPU, imagem e latência com e sem captura. Preservar ordem, sombras e fallback.

Dependências 07, 08 · S · `tools/t5`, `docs/BENCHMARKS.md`

**T5-23 · P3 · Reavaliar arquitetura de grande porte**

ECS, paralelismo, streaming, física geral e scripting introduzem contratos de manutenção independentes. Abrir uma decisão por tecnologia apenas com um limite observado, alternativa simples, custo, teste representativo e critério de reversão. Adiar as demais explicitamente.

Dependências 07, 09, 15 · S · `docs/ARCHITECTURE.md`, `docs/adr`

### Verificação de cada entrega

- Para T5-01 a 03, executar `cargo test --locked --test cli`, `cargo test --locked --test session` e, após compilar, `node tools/mcp/test.mjs target/debug/cryless.exe`. No Linux remover a extensão. Registrar a falha anterior e o resultado corrigido. Não deixar a suíte vermelha ao encerrar o primeiro bloco.
- Para código Rust, conferir `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo build --locked` e `cargo test --workspace --locked`. Para mudanças gráficas, incluir testes ignorados de sessão, SDK com `--live`, demonstração T4.2 e [rotas gráficas](../docs/DEVELOPMENT.md). Uma verificação cruzada não cobre execução Linux.
- Para medições, registrar carga, ambiente, amostras e versões. Separar valores medidos, contagens derivadas e indisponibilidades. Para investigação ou desenho de contrato, produzir um caso reproduzível e uma decisão justificada, inclusive quando a decisão for adiar.
- Atualizar documentos afetados e checklist com evidência. Alterações arquiteturais seguem ADR. Preservar operação sem IA no runtime. Uma entrega parcial não encerra a fase.

### Diagnóstico do primeiro controle

Os IDs originais e os oito controles continuam válidos. As evidências reproduzíveis e a matriz de plataformas estão em [T5](../docs/T5.md#controle-p0). A tabela diferencia falhas observadas de riscos a medir.

| Gravidade e prioridade | Evidência e causa | Impacto atual e futuro | Recomendação, dependências e aceite |
| --- | --- | --- | --- |
| Crítica · P0 · corrigida | A linha com duas operações devolveu released. A CLI rejeitava ID duplicado, a sessão escolhia o último em Value. | Um pedido ambíguo podia descartar a única cena. Edições persistentes ampliariam o dano. | T5-03, ler a linha tipada antes de despachar. Rejeitar duplicatas aninhadas e no envelope, preservar ID único e permitir consulta posterior. Teste ambiguous_fields passou. O SDK só pode operar sobre o objeto recebido. |
| Alta · P0 · corrigida | 22.375 → 92.949 bytes em Rust, promoção para f64. Mesmo caminho na criação e nos relatórios. | Reenvio bloqueado e respostas infladas a cada consulta. | T5-01/02, saída tipada conforme ADR 0007. Dez consultas e dez edições sem deriva, com testes de bits. |
| Alta · P0 · recuperável | 958 faces cabem sem remoção e excedem o teto com ela. Expoentes reescritos pelo cliente também excedem o teto. | Um agente poderia liberar a cena antes de verificar se consegue recriá-la. O risco cresce com novos atributos. | T5-02/03, conservar original, medir envelope e empacotar posições. Testes de recuperação e capacidade máxima passaram. Recalcular antes de ampliar o esquema. |
| Média · P1 · confirmada | A resposta interna de criação com 500 faces ainda tem 22.607 bytes. run.state também inclui a geometria, e o adaptador entrega texto e objeto. | Consultas repetem dados e a serialização ocupa a thread principal. Atraso de quadros é hipótese. | T5-04 após 03, medir as duas saídas e tempo de consulta com 1 e 500 faces. Aceitar resumo sem posições e manter consulta completa. |
| Média · P1 · risco de memória | Pico mediano +88 KiB em 500 faces. A linha é limitada, mas há buffers de desserialização e o SDK valida antes de medir. A causa da diferença de pico permanece aberta. | O teto de entrada não delimita RAM total. Sessões longas e clientes concorrentes precisam de evidência. | T5-07 após 01, separar processos Rust e Node, observar antes e depois de liberar em 1, 10 e 100 ciclos. Registrar tendência e dispersão. Não inferir vazamento dessa rodada. |
| Alta · P1 · confirmada por leitura | record descarta etapa e índices. Em live, uma falha gráfica pode retirar o renderer, deixando o cliente sem a causa em consultas posteriores. | Diagnóstico insuficiente hoje e recuperação automática frágil no jogo. | T5-05 após 03 e T5-08 após os pré-requisitos originais. Conferir evento correlacionado, falha de captura e reinício, inclusive após a entrada do evento 129 e o descarte do mais antigo. |
| Média · P1 · risco gráfico | Geometry::prepare compartilha faixas e exclui definições sem uso. Até 32 × 1.024 faces por passe, captura com segundo passe e leitura síncrona. | Trabalho cresce com referências. GPU lenta ou retenção física após stop não foram demonstradas. | T5-07/08, medir por backend com e sem captura, distinguir buffers lógicos e memória residente. Só antecipar T5-22 com gargalo reproduzível. |
| Alta · P1 · risco futuro | draw reenvia apenas olho/FOV após a primeira escrita. A geometria pertence à execução e as definições à cena. | Correto com a cena atual imutável. Mutação ao vivo sem invalidação deixaria dados gráficos obsoletos. | T5-10/13, manter edição parada até testar reconstrução e depois comparar capturas e uploads após mudar objeto, câmera e referências. |

**Ordem revisada.** T5-04 primeiro pelo volume medido e T5-05 pela recuperação. Executar T5-06 assim que houver Linux, antes de fechar o segundo controle. T5-07 deve explicar a variação de pico antes de mudar retenção. A leitura dos estudos de Bevy e wgpu foi confrontada com a propriedade de State, o empacotamento e os uploads atuais. A geometria retida permite reinício. Descartar handles não demonstra devolução física imediata. Continuam sem justificativa cache global, ECS, paralelismo ou alocador próprio. Manter P2 e P3 condicionais.

### Diagnóstico do segundo controle

| Gravidade e prioridade | Evidência e causa | Impacto e ação | Dependência e aceite |
| --- | --- | --- | --- |
| Média · P1 · T5-04 corrigida | Com 500 faces, a consulta completa entregou 24.571 bytes internos e 40.320 no SDK. O estado era sempre serializado e o adaptador o expunha em duas formas. | Acompanhamento repetia a geometria. O resumo evita a cópia e preserva o contrato completo. Ainda percorre objetos e assets. | Após 03, confirmar referências e IDs, alternar modos e medir 1 e 500 faces. Ver [controle](../docs/T5.md#controle-de-consultas-e-diagnósticos). |
| Alta · P1 · T5-05 corrigida | O evento perdia ação, asset e índice. Uma falha anterior à gravação também não tinha etapa. | O agente precisava adivinhar o recurso ou repetir uma falha. Preservar campos controlados e identificar etapa file também na preparação do destino. | Após 03, comparar face inválida, referência ausente e erro de arquivo. Manter eventos q1 a q128 depois de q0 a q128. |
| Média · P1 · privacidade | A operação inválida podia conter texto arbitrário e mensagens de driver podem carregar caminhos. O histórico as repetia. | Evitar retenção de texto externo, manter códigos e ações. A resposta imediata pode conter detalhes sensíveis. | T5-05, limitar a etiqueta, verificar que o caminho da captura não consta no histórico e revisar novos campos na T5-08. |

**Plataforma · alta · P1 · T5-06.** O LLVM do Mesa abortou nos dois servidores com CPU virtual max. A mesma imagem com Nehalem permitiu concluir a renderização por CPU. A hipótese é incompatibilidade da detecção de recursos do processador virtual. Conservar a identificação do modelo, versões e logs para reproduzir antes de mudar o renderer. A verificação depende de 02 e 03 e exige display efetivo, amostras de pixels, captura e reinício em cada rota. Não extrapolar para GPU física.

**Próxima sequência.** Com o controle de estabilização concluído, medir referências, memória entre ciclos e custo das consultas em T5-07. Na T5-08 cobrir falhas de superfície, mapa e dispositivo além da falha de arquivo verificada. T5-09 pode avançar sem dependência técnica. Manter cache, paralelismo e mudanças de arquitetura condicionados a evidência. T5-04 não mediu desempenho temporal.

### Prompt para delegar o primeiro bloco (histórico)

> Você é o agente de implementação da próxima entrega da T5 da Cry Less Engine. Trabalhe na raiz do repositório. Leia tasks/plan.md na seção T5, tasks/todo.md, docs/T5.md e os contratos e ADRs relacionados. Confira o Git e preserve as alterações locais, inclusive arquivos novos.
>
> Execute T5-01 a T5-03. Reproduza primeiro a cena de 500 faces que a CLI aceita, mas cujo estado devolvido excede 65.536 bytes no reenvio. Escreva a regressão, isole a causa e corrija a continuidade da edição sem perder precisão, quebrar cenas antigas ou simplesmente elevar o teto. Teste ciclos de consulta e edição, expansão por operações e limites de CLI, sessão Rust e MCP. Verifique se a sessão permanece utilizável após falha. Investigue casos vizinhos e diferencie defeitos confirmados de hipóteses.
>
> Execute as verificações aplicáveis do plano. Registre evidências, arquivos alterados, decisões, riscos e bloqueios. Atualize o checklist apenas com resultados verificados. Se algo bloquear uma rota, prossiga nas independentes. Encerre no primeiro ponto de controle com a próxima prioridade justificada. A T5 continua aberta.
