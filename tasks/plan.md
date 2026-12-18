# Plano de implementação: Cry Less Engine

## Estado atual

A fase 0 foi concluída com experimentos isolados e o [ADR 0002](../docs/adr/0002-mvp-platform.md). O clone local acompanha `origin/main`; os documentos de visão, requisitos, arquitetura e roadmap já existem no repositório público. A [fundação Rust](../docs/DEVELOPMENT.md) já executa o diagnóstico local.

| Área | Situação observada |
| --- | --- |
| Repositório | Público, MIT, clone local na branch `main` ligado a `origin` |
| Linguagem | Rust |
| Plataformas-alvo | Windows e Linux |
| Diferencial central | Fluxo estruturado que permita a agentes criar, executar e inspecionar jogos |
| Código executável | CLI com diagnóstico e cena 3D Orbit. Modelo de cena editável por JSON e inspeção sem GPU. Projetos mínimos e sessões locais por JSON e MCP |
| Decisões técnicas | winit, wgpu e WGSL aprovados para o MVP. ECS, scripting e formatos de assets em aberto |
| Benchmarks | Método e documento propostos; sem resultados medidos |
| Roadmap existente | Fundação, renderização e modelo mínimo de cena implementados. CI hospedada validada |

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

Adicionar assets, física, animação, áudio, iluminação e scripting conforme necessidades demonstradas e decisões registradas.

**Concluída quando:** um jogo pequeno usa o núcleo aprovado sem depender de funcionalidades ainda não priorizadas.

### Fase 6 — Eficiência verificável

Definir método reproduzível de profiling e benchmarks, acompanhar memória/CPU/GPU e detectar regressões.

**Concluída quando:** resultados podem ser repetidos e comparados em ambiente documentado.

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
