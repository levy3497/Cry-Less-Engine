# Arquitetura proposta

Esta arquitetura é conceitual. O [ADR 0003](../decisoes/0003-rust-foundation.md) registra a fundação implementada. A [cena mínima](../referencia/renderizacao.md) já separa ciclo de janela e desenho. A organização completa abaixo continua conceitual.

A Cry Less Engine é um projeto open-source sob licença MIT, conforme o arquivo [LICENSE](../../LICENSE). Contribuições seguem [CONTRIBUTING.md](../../CONTRIBUTING.md).

## Código atual

A CLI em `src/main.rs` despacha comandos. `src/scene/` integra a janela e o ciclo de eventos. `src/runtime.rs` valida e aplica as edições. `src/render/` contém a integração com a GPU e o shader. Exemplos para agentes ficam em `examples/scenes/`. Os protótipos históricos estão em `docs/historico/prototipos/`.

A [T5 inicial](../decisoes/0006-scene-meshes.md) mantém as definições de malha no estado validado e os recursos gráficos na execução. A sessão controla o descarregamento da cena.

O [ADR 0007](../decisoes/0007-scene-replay.md) mantém o estado tipado até a escrita da resposta. A sessão lê pedidos na thread de entrada e saída e aplica operações na principal. O formato compacto opcional de triângulos não altera a representação de CPU ou GPU.

A sessão oferece [consulta resumida e histórico de erros](../decisoes/0008-run-summary.md). O resumo lê quadro, objetos e referências diretamente da cena ativa. O renderer continua responsável pelo relatório gráfico completo.

## Camadas conceituais

1. **Interface para agentes:** CLI com JSON por linha e [adaptador MCP local](../referencia/mcp.md).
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

## Simulação do jogo de validação

[It Was Right There](../games/it-was-right-there/DESIGN.md) mantém a posição XZ em inteiros de 1/16. Teclado, replay e sessão comandada executam a mesma transição a 60 passos por segundo. No teclado, o acumulador aplica até oito passos por atualização, retém a fração de tempo e descarta passos inteiros excedentes. Foco perdido e reset zeram entradas e acumulador. Uma nova pressão inicia o relógio da entrada. Na sessão comandada, as mutações explícitas aguardam a execução, rodada e passo esperados. A apresentação lê a posição da partida e atualiza o slot do jogador sem alterar a cena instalada.

## Identidade da cena em sessão

Cada instalação de cena recebe uma revisão opaca. Para liberar a cena, o cliente apresenta a revisão que observou. A consulta funciona também sem janela. O [ADR 0009](../decisoes/0009-scene-revision.md) descreve o contrato e sua aplicação a operações futuras.
