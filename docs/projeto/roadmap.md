# Roadmap da Cry Less Engine

A Cry Less Engine está em alfa inicial. O [plano de execução](../planejamento/plano.md) organiza o trabalho; as [issues](https://github.com/levy3497/Cry-Less-Engine/issues) e os pull requests registram mudanças em andamento.

## Disponível na branch principal

- Build Rust e CI em Windows e Linux.
- Janela e renderização 3D básica, cenas JSON e captura de quadros.
- Sessão local via CLI e MCP para executar e inspecionar cenas.
- [Reach](../../examples/projects/reach/README.md), jogo pequeno feito só com dados.

Essas entregas validam partes do núcleo. Não demonstram suporte geral de produção, desempenho em hardware físico ou cobertura de outros gêneros.

## Prioridade: consolidar a base

Manter builds reproduzíveis, contratos claros e regressões para sessão, desenho, entrada, captura e replay. A cobertura gráfica em Linux da CI usa renderização por software; não generalizar para placas físicas.

## T6 encerrada no escopo inicial

A [T6](../historico/t6-apresentacao.md) levou a resolução de abertura à CLI, à sessão JSON e ao MCP. A janela passou a acompanhar o tamanho físico, retomar a apresentação preservando a partida e alternar tela cheia. O jogo de referência recebeu feedback visual e sonoro de vitória, além de ajustes de sombra, iluminação e materiais. Os dois ensaios com agentes foram executados e a coleta local de desempenho ficou disponível no [tutorial de analytics](../guias/analytics.md).

## Integrado em `next`

| Área | Capacidade disponível | Evidência |
| --- | --- | --- |
| Física e agenda | Um ator cinemático, corpos dinâmicos empurrados por ele, colisores, sensores e composição com ações e relógio. | [Colisores](../decisoes/0017-entity-colliders.md) e [Systems](../../examples/projects/systems/README.md) |
| Eventos | Histórico limitado e paginado, com cursor escopado ao run nas respostas. | [ADR 0016](../decisoes/0016-simulation-events.md) |
| Render | Materiais locais, padrões UV, flags de sombra e migração de Street. | [ADR 0019](../decisoes/0019-local-materials.md) |
| Animação | Clipes de rotação e translação com seleção e fase por entidade. | [Animação](../referencia/animacao.md) |
| Áudio | Cues ligados a WAV no catálogo e eventos reproduzíveis em headless. | [ADR 0021](../decisoes/0021-audio-resources.md) |
| Validação | Projetos portáveis em CI e coleta manual por fase em cenas sintéticas. | [Prova integrada](../../tools/verify-systems.py) e [analytics](../guias/analytics.md) |

## Próximas entregas propostas

1. **Execução autônoma e publicação.** Abrir uma cena por dados, avançar o relógio e reproduzir uma sequência de câmera sem pedidos externos. Validar um pacote genérico em outra pasta.
2. **Fluxo de arte 3D.** Carregar materiais texturizados de GLB e autorar ambiente e luzes artificiais em dados. Conferir uma cena nos backends suportados.
3. **Personagem e pelugem.** Provar uma transição de clipe e, em um showcase original, regiões de pelo com respostas distintas ao movimento.
4. **Autoria reutilizável.** Instanciar uma subcena duas vezes, ajustar uma instância e preservar a diferença ao salvar e reabrir.
5. **Paridade MCP e desempenho.** Estender os testes de contratos e expor os limites efetivos nas capacidades. Medir custo da pose e do passe de sombra em recortes próprios.

### Reusar bibliotecas Rust antes de implementar

A CLE já depende de bibliotecas Rust para janela, GPU, matemática, áudio de dispositivo e importação isolada. O trabalho futuro deve avaliar crates independentes e código Rust existente antes de criar algoritmos ou infraestrutura. A matriz abaixo é uma lista para avaliação, não aprovação de dependências.

| Área | Opção Rust a avaliar primeiro | Uso possível | Limite a verificar |
|---|---|---|---|
| Física 2D/3D | Rapier (rapier3d já integrado ao controlador cinemático, Apache-2.0) | Corpos rígidos, colisores, juntas, sensores, eventos e snapshots | Integrar o passo determinístico ao relógio de 60 Hz. Validar serialização e repetição de replay |
| Colisão geométrica | Parry, biblioteca Rust de geometria usada pelo ecossistema Rapier | Queries de forma, interseção e contato sem dinâmica rígida | Bom recorte quando o aceite precisa de queries ou movimento cinemático |
| Alternativa de física | Bindings Rust de Jolt via JoltC (jolt-rust/rolt, Apache-2.0 ou MIT) | Avaliar quando um projeto exigir especificamente Jolt | O wrapper declara desenvolvimento inicial e usa C e submódulos. Justificar FFI e custo de build por plataforma |
| Render | wgpu, já utilizado pela CLE | Preservar acesso multiplataforma à GPU e adicionar recursos às APIs atuais | Não trocar o backend por framework completo sem requisito concreto |
| ECS opcional | hecs ou bevy_ecs (MIT ou Apache-2.0) | Consultar se entidades e sistemas desacoplados virarem gargalo comprovado | Não introduzir ECS só para trocar structs. bevy_ecs amplia o modelo e as dependências |
| glTF | gltf de gltf-rs (MIT ou Apache-2.0) | Ler glTF 2.0 e inspecionar animações no lado host | Manter parsing não confiável dentro da fronteira WASM isolada até validar limites e ataques adversariais |
| Animação | Dados e interpolação atuais; protótipo isolado de bevy_animation ou bevy_animation_graph | Clips, transições e grafos de estado | As opções citadas integram-se a Bevy. Não podem obrigar a adoção do motor Bevy |
| Áudio | Kira ou Rodio com CPAL (MIT ou Apache-2.0) | Kira oferece relógios, canais, efeitos e áudio espacial. Rodio prioriza playback e decodificação | Comparar com o mixer atual, formatos, plataformas, latência e caminho headless |
| MCP em Rust | rmcp, SDK oficial Rust, e schemars | Considerar schemas e validação compartilhados entre Node e Rust | Provar paridade de schemas, permissões e mensagens antes de migrar |

Versões e atividade dos projetos mudam. Na issue de cada opção, conferir repositório, releases, licença, MSRV, dependências transitivas, CVEs, Windows/Linux, configuração de build, tamanho do artefato e compatibilidade com o lockfile. Repetir a revisão antes do merge.

Para cada candidata, criar um spike Rust pequeno por subsistema. Comparar a mesma fixture, replay, estado observável e casos negativos. Registrar build limpo, tamanho, dependências nativas e operação sem dispositivo ou GPU quando aplicável. Integrar a crate só após demonstrar que atende ao caso com custo menor que manter ou ampliar o módulo atual.

Rapier já atende ao recorte cinemático 3D da CLE. Dinâmica de corpos e juntas precisam de um critério de projeto e de provas próprias. Avaliar outro backend quando houver um requisito concreto que a implementação atual não atenda.

### Ordem de execução

1. Abrir uma issue por etapa com estado inicial, ação, resultado esperado e controle negativo.
2. Dividir etapas independentes em PRs curtos e nomeados pelo subsistema.
3. Integrar uma capacidade por vez em `next`; corrigir regressões antes da próxima.
4. Promover uma série estável à `main` por PR, e sincronizar `main` de volta a `next`.
5. Registrar ADR quando uma decisão alterar contrato público.

## Em avaliação

O suporte a física dinâmica, composição genérica de comportamentos e o caminho de publicação para outras plataformas continuam em avaliação. O [guia de testes funcionais](../guias/testes-funcionais.md) lista as provas executáveis da base atual.
