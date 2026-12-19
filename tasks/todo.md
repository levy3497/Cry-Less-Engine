# Próximos passos — Cry Less Engine

Use este checklist como estado de execução. Itens marcados como **existente** são observáveis no repositório atual; itens **pendentes** ainda precisam ser executados e verificados.

## Onde estamos

### Existente

- [x] Repositório público `levy3497/Cry-Less-Engine` e licença MIT.
- [x] README e documentação de visão, requisitos e arquitetura.
- [x] Roadmap proposto com sete fases.
- [x] Princípios iniciais registrados em `docs/adr/0001-project-principles.md`.
- [x] Escopo funcional do MVP confirmado: ciclo completo do projeto até execução, inspeção e captura em Windows e Linux.
- [x] Branch inicial `main` ligada ao remoto `origin`.
- [x] Stack do MVP e fronteiras registradas no [ADR 0002](../docs/adr/0002-mvp-platform.md).
- [x] Workspace Rust e ferramenta de diagnóstico local.
- [x] Quatro verificações aprovadas na [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616) para Windows, Linux, Wayland e X11.
- [x] Cena 3D embutida, captura e diagnóstico por `cryless scene`.
- [x] Abertura de projeto e controle da sessão pela [CLI e pelo MCP](../docs/MCP.md).

### Pendências

- [ ] Execução de projetos de jogo independentes.
- [ ] Ampliar validação gráfica para AMD e NVIDIA em Windows e Linux.
- [ ] Ampliar os [benchmarks locais da T5](../docs/T5.md) com cargas representativas.

## Fase 0 concluída: escopo e decisões

### T0.1 — Definir a prova de conceito

**Descrição:** especificar o menor fluxo que demonstre a proposta da engine para um contribuinte e para um agente de IA.

**Critérios de aceitação:**
- [x] Define entrada do projeto, operações disponíveis e resultado esperado.
- [x] Define quais dados estruturados, diagnósticos e captura serão demonstrados.
- [x] Declara explicitamente o que ficará fora do primeiro marco.
- [x] Define validação observável sem inventar metas de desempenho ainda não medidas.

**Evidência:** [Especificação da prova de conceito](../docs/PROOF_OF_CONCEPT.md) com operações, dados, roteiro de validação e exclusões. Execução verificada na T4.2.

**Dependências:** nenhuma.

**Tamanho estimado:** pequeno.

### T0.2 — Validar opções técnicas mínimas

**Descrição:** comparar opções atuais de janela/renderização e testar um caminho mínimo em Windows e Linux; limitar a pesquisa ao que desbloqueia a prova de conceito.

**Critérios de aceitação:**
- [x] Registra opções examinadas e fontes atuais.
- [x] Compara manutenção, licença, suporte às plataformas, integração e riscos.
- [x] Executa um protótipo descartável ou equivalente para validar os principais riscos.
- [x] Recomenda uma escolha com evidências e limitações explícitas.

**Evidência:** [Comparação e execução do protótipo](../docs/T0.2.md) no Windows e em VM Linux com Xvfb e Mesa softpipe. [Rodada complementar com winit e wgpu](../experiments/t02-wgpu/README.md) executada nas duas plataformas, incluindo falhas de inicialização e shader inválido. Wayland nativo, X11 e sessão mista verificados em VM com Vulkan por CPU.

**Dependências:** T0.1.

**Tamanho estimado:** médio.

### T0.3 — Registrar decisões iniciais em ADRs

**Descrição:** registrar apenas decisões necessárias para começar a fundação e a cena renderizada; deixar decisões prematuras abertas.

**Critérios de aceitação:**
- [x] Registra a stack mínima escolhida e as alternativas rejeitadas com motivos.
- [x] Define fronteiras iniciais sem criar crates vazios para subsistemas hipotéticos.
- [x] Identifica questões ainda abertas, como ECS ou scripting, sem presumir respostas.

**Evidência:** [ADR 0002](../docs/adr/0002-mvp-platform.md) aceito com alternativas, fronteiras e questões abertas.

**Dependências:** T0.1 e T0.2.

**Tamanho estimado:** pequeno.

## Fase 1 — fundação e CI

### T1.1 — Criar workspace mínimo e comandos de desenvolvimento

**Critérios de aceitação:**
- [x] Estrutura Rust contém apenas módulos/crates exigidos pelo protótipo.
- [x] Instruções reproduzíveis de setup, execução e validação estão documentadas.
- [x] Tratamento inicial de erros, logging e configuração tem contratos explícitos.

**Evidência:** [ADR 0003](../docs/adr/0003-rust-foundation.md) e [comandos e resultados](../docs/DEVELOPMENT.md). Três testes passaram no Windows GNU e três em Linux Debian sob QEMU com compilação cruzada.

**Dependências:** T0.3.

**Tamanho estimado:** médio.

### T1.2 — Preparar validação contínua em Windows e Linux

**Critérios de aceitação:**
- [x] Workflow inclui os comandos da fundação em Windows e Linux e testes separados para Wayland nativo e X11.
- [x] Checks e logs acessíveis no [PR #1](https://github.com/levy3497/Cry-Less-Engine/pull/1/checks). A [CI do PR #1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50391570616) passou nos quatro jobs. Não houve falha hospedada para inspecionar.
- [x] A documentação explica limitações específicas de cada plataforma.

**Evidência local:** [workflow](../.github/workflows/ci.yml) validado com actionlint 1.7.12. Três testes passaram em cada sistema. O [script gráfico](../ci/display.sh) passou no Debian em QEMU com Weston e Xvfb. [Reprodução e limites](../docs/DEVELOPMENT.md#integração-contínua).

**Dependências:** T1.1.

**Tamanho estimado:** pequeno/médio.

## Fase 2 — cena mínima

- [x] **T2.1 — Cena renderizada mínima:** janela fixa, ciclo de eventos, câmera orbital, cubo texturizado, captura e diagnóstico JSON.

**Evidência:** [implementação](../src/scene/mod.rs), [reprodução](../docs/DEVELOPMENT.md#cena-orbit) e [testes da T2.1](../docs/RENDERING.md#verificação-da-t21). Windows com Vulkan e D3D12, Linux com Vulkan em Wayland nativo e X11. CI gráfica atualizada para o binário da engine.

## Fase 3 — modelo de cena

- [x] **T3.1 — Modelo mínimo de runtime/cena:** estado, câmera, IDs e transformações de cubos editáveis em lote. Inspeção sem GPU e renderização do estado efetivo.

**Evidência:** [ADR 0004](../docs/adr/0004-scene-state.md), [contrato](../docs/SCENES.md), [testes](../tests/cli.rs) e [exemplo](../examples/scenes/pair.json). Em 18/12/2026 passaram 7 testes no Windows GNU e 8 no Linux Debian em QEMU com compilação cruzada. Orbit e a cena com dois objetos passaram em Vulkan e D3D12 no Windows e Vulkan por CPU com Weston e Xvfb no Linux. Os testes gráficos conferem cores e separação dos objetos. Sem GPU física no Linux ou NVIDIA nesta rodada.

## Fase 4 — Operações estruturadas

- [x] Planejamento da T4.1 após o [merge do PR #1](https://github.com/levy3497/Cry-Less-Engine/pull/1). [Plano de implementação](../docs/superpowers/plans/2026-12-18-t4-session.md) e [ADR 0005](../docs/adr/0005-local-session.md).
- [x] **T4.1 — Operações estruturadas:** sessão Rust e adaptador MCP validados localmente. [Evidências e limitações](../docs/superpowers/plans/2026-12-18-t4-session.md#evidências-locais-de-18122026).
  - [x] Abrir projeto e responder a pedidos correlacionados sem GPU.
  - [x] Criar cena e recuperar erros com diagnósticos por requisição.
  - [x] Iniciar, inspecionar e parar execuções sem bloquear o desenho.
  - [x] Capturar um quadro e testar desconexão e encerramento nos três ambientes.
  - [x] Expor sete ferramentas por MCP stdio e conectar um cliente do SDK no Windows e no Linux com Wayland e X11.
- [x] [CI hospedada da T4.1](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50405772650) aprovada na revisão `8ebcce4`.
- [x] **T4.2 — Demonstração ponta a ponta.** [Roteiro e resultados](../docs/PROOF_OF_CONCEPT.md) na revisão `7cc3241` em Windows, Wayland e X11. O cliente do SDK executou 11 chamadas e 12 verificações por ambiente. Capturas e registros detalhados permanecem fora do Git.

## Fase 5 — Capacidades de jogo

- [x] **T5 inicial, fluxo de malhas no Windows** — [ADR 0006](../docs/adr/0006-scene-meshes.md), [exemplo](../examples/scenes/pyramids.json) e [evidências locais](../docs/T5.md).
  - [x] Validar a entrada atômica, listar referências, compartilhar geometria e textura e liberar a cena parada.
  - [x] Exercitar CLI, MCP, reinício e capturas em Windows. Comparar as cenas anteriores em Vulkan e D3D12.
  - [x] Medir carga, alocações e apresentação. Conferir escritas de uniforme e verificar o alvo Linux com compilação cruzada de metadados.
  - [x] Executar binários Linux no Debian e os dois scripts gráficos com MCP. Ver segundo controle.
  - [x] Repetir com toolchain Linux nativa. [CI do PR #3](https://github.com/levy3497/Cry-Less-Engine/actions/runs/50514583762)
  - [ ] Medir GPU, VRAM e comportamento sob pressão de memória em hardware adicional. A [rodada Windows com pouca folga de RAM](../docs/T5.md#gpu-e-memória-com-pouca-folga-no-windows) cobre o adaptador já utilizado.
- [x] **T5+ — Priorizar capacidades adicionais:** registrar a ordem audiovisual e as condições para reavaliar assets, física, animação e scripting. [Resultados da T5](../docs/T5.md#t5-18--malha-indexada-e-uvs)
- [ ] **T6+ — Evolução audiovisual, profiling e benchmarks:** detalhar em issues as [frentes propostas](../docs/ROADMAP.md#fase-6--evolução-audiovisual-e-eficiência-verificável) e registrar medições reproduzíveis.
- [ ] **T7+ — Casos generalistas:** validar os gêneros previstos na documentação.

### T5 — Fila de execução

[Plano, reprodução, dependências e critérios de aceite](plan.md#t5--plano-para-o-próximo-agente). Propostas abertas para o agente seguinte. Cada controle deve registrar comandos, ambiente e evidências. Se uma frente estiver bloqueada, registrar a causa e prosseguir nas independentes.

**Integridade da edição**

- [x] T5-01 · P0 · Reproduzir a perda de edição
- [x] T5-02 · P0 · Garantir estado reutilizável
- [x] T5-03 · P0 · Conferir os limites em cada transporte
- [x] **Controle depois de T5-03** — Revalidar o caso de 500 faces e os limites dos três transportes. Não avançar o contrato se a edição ainda perder dados.

**Evidência de 18/12/2026** — [Controle P0](../docs/T5.md#controle-p0), [diagnóstico](plan.md#diagnóstico-do-primeiro-controle) e [ADR 0007](../docs/adr/0007-scene-replay.md). Reenvio Rust de 92.949 para 22.421 bytes. Recuperação por f32le, limites dos três transportes e manifesto, rejeição de campos duplicados antes de liberar a cena. Windows passou em 24 testes automáticos, sessão gráfica, SDK, demonstração e capturas. Linux somente check cruzado. Próximo item T5-04. T5-07 deve investigar o pico mediano adicional de 88 KiB na carga de 500 faces.

**Operação por agentes e plataformas**

- [x] T5-04 · P1 · Consultar uma execução sem retransmitir geometria
- [x] T5-05 · P1 · Preservar a causa de erros
- [x] T5-06 · P1 · Fechar a validação de plataforma
- [x] **Controle depois de T5-06** — Conferir custo da consulta, qualidade dos diagnósticos e resultados separados por sistema.

**Evidência de 18/12/2026** — [Segundo controle](../docs/T5.md#controle-de-consultas-e-diagnósticos) e [ADR 0008](../docs/adr/0008-run-summary.md). Em Windows, 500 faces produziram 24.571 / 318 bytes na sessão e 40.320 / 780 no SDK (completo / resumo). Histórico correlacionado e descarte do evento mais antigo verificados. Windows passou em 25 testes automáticos, sessão e SDK com Vulkan e capturas Vulkan e D3D12. Os executáveis compilados no Windows para Linux rodaram em Debian sob QEMU, com 26 testes automáticos, SDK, Weston e Xvfb com lavapipe. Pendências separadas de build nativo, CI hospedada e GPU física.

**Estabilização entre T5-06 e T5-07**

- [x] T1 e T4 · Tratar pipes fechados, argumentos de sessão e diagnósticos recuperáveis.
- [x] T2 · Validar a opacidade do piso e as capturas de referência em Vulkan e D3D12.
- [x] T3 e T5 · Alinhar registros e limites em f32, validar geometria fina e preservar a orientação.
- [x] T4 e T5 · Consultar a revisão da cena e impedir liberações obsoletas na sessão direta e no MCP.
- [x] MCP · Verificar prazo, cancelamento e consumo de resposta atrasada.
- [x] **Controle de estabilização** — Verificações por plataforma registradas em [T5](../docs/T5.md#estabilização-t1t5).

**Custo, falhas e cenário**

- [x] T5-07 · P1 · Medir custo de referências e ciclos de carga
- [x] T5-08 · P1 · Testar falhas durante desenho e captura
- [x] T5-09 · P1 · Definir o primeiro jogo de validação
- [x] **Controle depois de T5-09** — Registrar medições, falhas de recuperação e cenário escolhido. Priorizar qualquer perda de dados comprovada.

T5-07 e T5-08 concluídas. As [medições e verificações](../docs/T5.md#t5-07--referências-e-ciclos-de-carga) estão registradas. A T5-09 fechou o cenário e o roteiro de [It Was Right There](../docs/games/it-was-right-there/README.md). A cena foi inspecionada na CLI. A execução da partida e os comandos de verificação estão na [validação](../docs/games/it-was-right-there/VALIDACAO.md#execução).

**Edição de sessão**

- [x] T5-10 · P1 · Editar a cena parada de forma atômica
- [x] T5-11 · P1 · Expor edição e recuperação pelo MCP
- [x] **Controle depois de T5-11** — Editar e recuperar uma cena sem perder a definição compartilhada.

**Tempo, desenho e entrada**

- [x] T5-12 · P1 · Separar simulação de apresentação
- [x] T5-13 · P1 · Atualizar apenas objetos alterados
- [x] T5-14 · P1 · Controlar o movimento por entrada reproduzível
- [x] **Controle depois de T5-14** — Comparar movimento sem GPU e captura. Repetir a regressão da cena fixa.

**Jogo verificável**

- [x] T5-15 · P1 · Validar colisão e objetivo do jogo
- [x] T5-16 · P1 · Executar o jogo por agente
- [x] T5-17 · P1 · Demonstrar o ciclo completo pelo SDK
- [x] **Controle depois de T5-17** — Demonstrar partida completa, reinício e execução sem SDK. Listar ambientes sem evidência.

**Conteúdo e vida útil**

- [x] T5-18 · P2 · [Comparar malha indexada e UVs](../docs/T5.md#t5-18--malha-indexada-e-uvs)
- [x] T5-19 · P2 · [Planejar persistência e importação de projeto](../docs/T5.md#t5-19--plano-de-persistência-e-importação)
- [x] T5-20 · P2 · [Reavaliar descarregamento individual](../docs/T5.md#t5-20--retenção-e-descarregamento)
- [x] **Controle depois de T5-20** — Mantidos esquema 1 e retenção por cena. O contrato proposto de persistência tem cenários de aceite próprios.

**Expansões condicionais**

- [x] T5-21 · P2 · [Priorizar apresentação e som pelo jogo](../docs/T5.md#t5-21--prioridades-observadas-no-jogo)
- [x] T5-22 · P3 · [Reavaliar custo de desenho e captura](../docs/T5.md#t5-22--custo-de-desenho-e-captura)
- [x] T5-23 · P3 · [Reavaliar arquitetura de grande porte](../docs/T5.md#t5-23--decisões-por-evidência)
- [x] **Controle depois de T5-23** — Feedback de vitória lidera o trabalho audiovisual. Reavaliar captura e arquitetura conforme as cargas registradas.

## T5 Nightly — Fila de execução

A [T5 Nightly](../docs/T5_NIGHTLY.md) mantém a referência jogável da T5 e prepara uma base mais estável e mensurável para T6. Os itens abaixo estão em planejamento.

- [ ] T5N-01 · Fixar a linha de base em release para as cargas de 512 e 32.768 triângulos.
  - Parcial: séries de captura, cinco pares A/A por condição e uma execução contínua por condição em Vulkan e D3D12; [resultados e limites do método](../docs/T5_NIGHTLY_BASELINE.md). Faltam repetição suficiente para limites de regressão e medições separadas dos estágios.
- [ ] T5N-02 · Medir quadro comum e captura por fase, com métricas de GPU quando disponíveis.
  - Parcial: [instrumentação experimental CPU](../docs/T5_NIGHTLY_STAGES.md) registra fases e passes, com evidência em Windows; medição de interferência e timestamps GPU continuam pendentes.
- [ ] T5N-03 · Capturar o passo 191 e corrigir defeitos de captura com reprodução.
  - Parcial: o SDK em release capturou 191, 192 e reset no Windows com Vulkan e D3D12, sobre `e909287` com a alteração local de teste; evidências locais em `target/evidence/nightly-vulkan` e `target/evidence/nightly-dx12`. As reproduções de falhas de captura seguem pendentes.
  - Expiração injetada após `flush`: a verificação antes da publicação evita o link tardio e mantém a limpeza e o destino existente. Teste unitário e SDK em release passaram; evidências gráficas posteriores em `target/evidence/nightly-after-deadline-vulkan` e `target/evidence/nightly-after-deadline-dx12`. O prazo permanece cooperativo; outras reproduções seguem pendentes.
  - Destino ocupado por arquivo: teste gráfico em Vulkan e D3D12 confirma erro na preparação do diretório, preservação do arquivo e estado, e captura posterior válida. Testes existentes cobrem callback tardio e fechamento durante captura; seguem pendentes reproduções adicionais de falhas no fluxo completo.
- [ ] **Controle 1** · Conferir linha de base repetida, oráculos 191/192/reset e cobertura de medições por fase.
- [ ] T5N-04 · Comparar cópia da superfície com segundo passe e validar fallback.
  - Parcial: [comparação exploratória](../docs/T5_NIGHTLY_SURFACE.md) passou oráculos gráficos locais e mediu captura nas cargas de 512 e 32768 triângulos; auditoria independente confirmou os cálculos, mas benefício permanece inconclusivo.
- [ ] T5N-05 · Testar uma otimização guiada pelo gargalo ou registrar o adiamento justificado.
- [ ] **Controle 2** · Conferir resultados A/B, caminho de retorno e regressões disponíveis.
- [ ] T5N-06 · Registrar compatibilidade e pressão de memória na matriz AMD, Intel e NVIDIA disponível.
  - Parcial: [matriz local](../docs/T5_NIGHTLY_MATRIZ.md) registra Windows AMD e amostras de memória; outras células e regressões permanecem pendentes.
- [ ] T5N-07 · Consolidar correções, resultados e pendências externas para a passagem à T6.

## T6 — Planejamento

O [marco jogável da T5](plan.md#estado-atual) está verificado na branch de jogo e em revisão. A fila T5-01 a T5-23 foi executada. A Nightly prepara a próxima base enquanto a validação complementar em hardware adicional segue aberta. A T6 permanece em planejamento.

- [ ] T6-01 · Revalidar o jogo na base de integração após fechar as pendências da T5.
- [ ] T6-02 · Parametrizar projeção e leitura do framebuffer.
- [ ] T6-03 · Configurar resolução inicial pela CLI e pela sessão.
- [ ] T6-04 · Validar redimensionamento, DPI, captura e retomada.
- [ ] **Controle de apresentação** · Conferir tamanho, enquadramento e invariantes da partida na matriz gráfica disponível.
- [ ] T6-05 · Calibrar a investigação de regressões com o jogo de referência.
- [ ] T6-06 · Comparar uma melhoria audiovisual por vez, com evidência e custo.
- [ ] T6-07 · Rodar um caso desconhecido pelo agente e verificar a correção de forma independente.
- [ ] **Controle de autonomia** · Registrar os resultados e decidir quais capacidades adicionais da engine se justificam.
- [ ] T6-08 · Isolar custo de desenho ou captura quando um cenário exceder o orçamento medido.

Consulte a [sequência proposta](plan.md#sequência-proposta-para-a-t6), o [plano técnico da T6](../docs/T6.md) e o [protocolo de validação](../docs/AGENT_VALIDATION.md).

## Regras para atualizar esta lista

- Marcar um item concluído somente depois de verificar seus critérios e registrar evidência.
- Mudanças de arquitetura devem apontar para o ADR relacionado.
- Atualizar o estado junto com cada entrega; manter dúvidas técnicas como pendências explícitas.
- Registrar a execução hospedada pelo link do check ou do pull request.
