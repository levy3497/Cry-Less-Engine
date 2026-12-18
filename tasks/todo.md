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
- [ ] Benchmarks com resultados reproduzíveis.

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
- [ ] **T5+ — Capacidades adicionais:** priorizar assets, física, animação, áudio, iluminação e scripting conforme casos de uso reais.
- [ ] **T6+ — Profiling e benchmarks:** estabelecer método e resultados reproduzíveis antes de anunciar desempenho.
- [ ] **T7+ — Casos generalistas:** validar os gêneros previstos na documentação.

## Regras para atualizar esta lista

- Marcar um item concluído somente depois de verificar seus critérios e registrar evidência.
- Mudanças de arquitetura devem apontar para o ADR relacionado.
- Atualizar o estado junto com cada entrega; manter dúvidas técnicas como pendências explícitas.
- Registrar a execução hospedada pelo link do check ou do pull request.
