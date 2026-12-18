# Arquitetura proposta

Esta arquitetura é conceitual. O [ADR 0003](adr/0003-rust-foundation.md) registra a fundação implementada. A [cena mínima](RENDERING.md) já separa ciclo de janela e desenho. A organização completa abaixo continua conceitual.

A Cry Less Engine é um projeto open-source sob licença MIT, conforme o arquivo [LICENSE](../LICENSE). Contribuições seguem [CONTRIBUTING.md](../CONTRIBUTING.md).

## Código atual

A CLI em `src/main.rs` despacha comandos. `src/scene/` integra a janela e o ciclo de eventos. `src/runtime.rs` valida e aplica as edições. `src/render/` contém a integração com a GPU e o shader. Exemplos para agentes ficam em `examples/scenes/`. Os protótipos históricos estão em `experiments/`.

## Camadas conceituais

1. **Interface para agentes:** CLI com JSON por linha e [adaptador MCP local](MCP.md).
2. **Desenvolvimento e validação:** build, testes, inspeção, profiling, logs e captura.
3. **Runtime:** ciclo de vida, cenas, eventos, ECS e carregamento de recursos necessários ao jogo.
4. **Sistemas de jogo:** gráficos, simulação, conteúdo, áudio e gameplay.
5. **Abstração de plataforma:** janela, entrada, armazenamento, CPU e acesso a GPU.

A camada de ferramentas e o runtime devem ser separáveis. O runtime final deve incluir apenas capacidades usadas pelo jogo.

## Fluxo esperado de operação

Um agente envia uma operação estruturada; a engine valida formato, permissões e referências; executa ou rejeita a operação com diagnóstico estruturado; o agente consulta o estado, executa o jogo e obtém evidências para revisão.

## Princípios de modularidade

- Definir contratos antes de permitir trabalho paralelo em subsistemas.
- Evitar dependências circulares.
- Manter acesso e mutações de cena explícitos e auditáveis.
- Separar formatos de projeto das representações internas quando isso reduzir acoplamento.
- Não criar crates vazios para representar uma arquitetura ainda não testada.

## Organização Rust futura

Foi sugerido um workspace com crates para core, plataforma, renderização, ECS/cenas, assets, física, animação, áudio, scripting, ferramentas para IA, diagnósticos e runtime. Isso é apenas uma proposta. A granularidade deve acompanhar fronteiras reais e só será registrada em ADR após protótipos.

## Pendências de arquitetura

- ECS próprio ou biblioteca.
- Fronteiras entre cena e ECS.
- Modelo de plugins e recursos opcionais.
- Formato de configuração e serialização.
- Interface de scripting e hot reload.
- Protocolo e modelo de permissões das ferramentas de agentes.
- Política de compatibilidade de projetos e assets.
