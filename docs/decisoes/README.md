# Registros de decisão arquitetural

ADRs registram decisões relevantes, contexto, alternativas, consequências e estado. São registros de decisões no momento de sua formulação; extensões posteriores e o contrato vigente são indicados no início de cada registro quando aplicável. Eles evitam que recomendações ou hipóteses sejam tratadas como decisões aprovadas.

Os registros de 0004 a 0062 tratam da primeira engine, com cenas em JSON, que o [ADR 0063](0063-rewrite-for-agents.md) substituiu; o que citam de código e guias está no [último commit que a tinha](https://github.com/levy3497/Cry-Less-Engine/tree/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab). O [0017](0017-entity-colliders.md) ainda vale para a versão do Rapier.

## Estados

- **Proposta:** aguardando avaliação.
- **Aceita:** decisão em vigor.
- **Integrada:** a implementação do recorte consta na linha de desenvolvimento. Não implica que o recurso esteja completo ou que toda proposta original tenha sido aprovada.
- **Substituída:** decisão substituída por ADR posterior.
- **Rejeitada:** alternativa avaliada e não escolhida.

## Índice

- [0001 — Princípios de projeto](0001-project-principles.md)
- [0002 — Plataforma, renderização e fronteiras do MVP](0002-mvp-platform.md)
- [0003 — Fundação Rust e diagnóstico local](0003-rust-foundation.md)
- [0004 — Estado de cena e edições locais](0004-scene-state.md)
- [0005 — Sessão local de projetos e execuções](0005-local-session.md)
- [0006 — Malhas locais à cena](0006-scene-meshes.md)
- [0007 — Reenvio do estado e integridade dos pedidos](0007-scene-replay.md)
- [0008 — Consulta resumida e histórico de erros](0008-run-summary.md)
- [0009 — Revisão da cena em memória](0009-scene-revision.md)
- [0010 — Recuperação de execução e publicação de captura](0010-run-recovery.md)
- [0011 — Capacidade de instâncias independente do transporte](0011-instance-buffer.md)
- [0012 — Leitura do catálogo local de projeto](0012-project-catalog.md)
- [0013 — Fronteiras de importação e sessão](0013-import-isolation.md)
- [0014 — Orçamento de cena e carregamento em lotes](0014-scene-budget.md)
- [0015 — Conteúdo, comandos e recursos de projeto](0015-project-runtime.md)
- [0016 — Histórico lógico com cursor](0016-simulation-events.md)
- [0017 — Colisores por entidade e controle cinemático](0017-entity-colliders.md)
- [0018 — Composição de ações, controle cinemático e tempo](0018-composed-simulation.md)
- [0019 — Materiais locais resolvidos antes dos passes](0019-local-materials.md)
- [0020 — Clips de animação por rig](0020-animation-clips.md)
- [0021 — Cues com áudio do catálogo](0021-audio-resources.md)
- [0022 — Reprodução autônoma](0022-autonomous-playback.md)
- [0023 — Jogo interativo de projeto](0023-interactive-play.md)
- [0024 — Pacote genérico de projeto](0024-project-package.md)
- [0025 — Textura de cor base em GLB](0025-base-color-texture.md)
- [0026 — Marcações no tempo e câmera interpolada](0026-timeline-camera.md)
- [0027 — Snapshot salvo como cena inicial](0027-startup-snapshot.md)
- [0028 — Criação de projeto](0028-new-project.md)
- [0029 — Texto na tela](0029-screen-text.md)
- [0030 — Observar a execução por texto](0030-describe-run.md)
- [0031 — Remover o jogo de grade embutido](0031-remove-grid-game.md)
- [0032 — Remover nomes de material de um jogo](0032-remove-named-materials.md)
- [0033 — Aparência padrão neutra](0033-neutral-defaults.md)
- [0034 — Nomes neutros no estado da partida](0034-game-report-names.md)
- [0035 — Som de passo declarado pelo projeto](0035-walk-step-cue.md)
- [0036 — Progresso salvo](0036-saved-progress.md)
- [0037 — Luz ambiente e luzes pontuais](0037-ambient-and-point-lights.md)
- [0038 — Troca de clipe com transição](0038-clip-transitions.md)
- [0039 — Corpos dinâmicos](0039-dynamic-bodies.md)
- [0040 — Formato curto: formas prontas](0040-ready-shapes.md)
- [0041 — Modelos reusáveis](0041-reusable-models.md)
- [0042 — Valores padrão omitidos](0042-default-values.md)
- [0043 — Ler e editar um pedaço](0043-read-and-edit-parts.md)
- [0044 — Contadores e condições](0044-counters-and-conditions.md)
- [0045 — Criar e remover objetos no jogo](0045-presence.md)
- [0046 — Trocar de cena](0046-scene-change.md)
- [0047 — Câmera que segue o ator](0047-camera-follow.md)
- [0048 — Patrulha](0048-patrol.md)
- [0049 — Gatilhos por objeto, condições e temporizador](0049-game-logic.md)
- [0050 — Queda, pulo e diagonal do ator](0050-actor-movement.md)
- [0051 — Saída de sensor e cancelamento de temporizador](0051-exit-and-cancel.md)
- [0052 — Atrito e restituição](0052-surface-values.md)
- [0053 — Ajuste por instância de modelo](0053-instance-overrides.md)
- [0054 — Várias texturas de cor base por GLB](0054-several-textures.md)
- [0055 — Mipmaps nas texturas de cor base](0055-mipmaps.md)
- [0056 — Modos de borda das texturas](0056-texture-wrap.md)
- [0057 — Iluminação em espaço linear](0057-color-space.md)
- [0058 — Consulta de raio](0058-ray-query.md)
- [0059 — Ação de impulso](0059-impulse-action.md)
- [0060 — Recorte por alpha](0060-alpha-cutout.md)
- [0061 — Patrulha sólida](0061-kinematic-patrols.md)
- [0062 — Controle alternado](0062-switched-control.md)
- [0063 — Jogo em Rust, programado por agentes](0063-rewrite-for-agents.md)
- [0064 — Shader de superfície do jogo](0064-surface-shaders.md)
- [0065 — Passes de tela em cadeia](0065-screen-passes.md)

## Modelo

Crie um arquivo numerado usando o padrão NNNN-titulo-curto.md com:

- Estado e data.
- Contexto e problema.
- Decisão.
- Alternativas consideradas.
- Consequências positivas, negativas e riscos.
- Evidência ou critério para reavaliar.
