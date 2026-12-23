# Arquitetura

A Cry Less Engine separa o documento do projeto, o estado de execução e a apresentação. Um projeto carrega cenas por dados; alterar regras declarativas, geometria ou material não exige recompilar a engine. O motor é Rust e a camada de ferramentas não contém lógica de jogo.

## Mapa do código

| Fronteira | Módulos | Responsabilidade |
| --- | --- | --- |
| Entrada | `src/main.rs`, `src/session/`, `tools/mcp/` | CLI, sessão JSONL, papéis, comandos e adaptação MCP local |
| Projetos e assets | `src/project.rs`, `src/import.rs`, `importer/`, `src/model.rs` | Manifesto, snapshots, referências de catálogo, decodificação WASM e validação do host |
| Autoria | `src/runtime.rs`, `src/runtime/` | Estado, operações, formas, modelos, materiais, orçamentos e revisão |
| Simulação | `src/simulation.rs`, `src/simulation/systems.rs`, `src/physics.rs`, `src/actions.rs`, `src/events.rs` | Agenda a 60 Hz, movimento, Rapier, ações, sinais, temporizadores e histórico |
| Apresentação | `src/scene/`, `src/render/`, `src/animation.rs`, `src/text.rs` | Janela, passes wgpu, pose, texto, buffers, visibilidade, luz e captura |
| Áudio e progresso | `src/audio/`, `src/audio.rs`, `src/progress.rs` | Cues, dispositivo e progresso limitado |
| Verificação | `tests/`, `tools/verify-*.py`, `ci/` | Regressões, projetos portáteis e matriz gráfica |

O workspace contém o executável e o importador; não existe ECS próprio completo nem divisão em crates de todos os subsistemas. A divisão acompanha as fronteiras reais. [Cargo.toml](../../Cargo.toml) e o [índice de ADRs](../decisoes/README.md) registram dependências e escolhas.

## Fluxos de dados

1. O operador abre um projeto e define papel, caminho e orçamento do processo. A engine valida manifesto e assets.
2. A sessão instala uma cena com revisão opaca. Edições da cena parada exigem a revisão observada; o resultado retorna delta, sem alterar parcialmente um estado inválido.
3. O run mantém a simulação separada da cena autorada. Ações e movimento obedecem à mesma agenda. A física tem autoridade sobre entidades com colisor. O histórico lógico retém eventos pagináveis; reset e mudança de cena são fronteiras de estado.
4. A apresentação lê transformações, materiais, câmera, poses e texto. Janela e captura compartilham o desenho; o modo headless não inicializa a GPU nem o dispositivo de áudio.
5. O agente consulta estado, eventos ou `run.describe` por texto. Capturas servem para propriedades visuais que a representação textual não prova. Salvamentos exigem cena parada e preservam arquivos anteriores.

A [referência de cenas](../referencia/cenas.md), a [referência MCP](../referencia/mcp.md) e o [ADR 0018](../decisoes/0018-composed-simulation.md) detalham esses contratos.

## Relógio, recursos e segurança

Teclado, execução autônoma e sessão comandada compartilham a transição a 60 Hz. No teclado, o acumulador limita a recuperação a oito passos por atualização. Na sessão, mutações aguardam execução, rodada e passo esperados. A apresentação não altera o documento de autoria.

A carga de assets não confiáveis passa pelo importador WASM compilado com a engine; o processo nativo permanece sob autoridade do operador. Papéis, limites e publicação sem sobrescrita são salvaguardas distintas. Consulte [ADR 0013](../decisoes/0013-import-isolation.md) e [ADR 0014](../decisoes/0014-scene-budget.md).

## Evolução

Não introduzir ECS, novas crates, scripting ou backend sem necessidade verificável. Preservar o runtime generalista, as mensagens pequenas e a propriedade dos dados. Os próximos recortes e seus critérios estão no [roadmap](roadmap.md).
