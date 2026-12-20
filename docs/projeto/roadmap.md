# Roadmap da Cry Less Engine

A Cry Less Engine está em alfa inicial. O [plano de execução](../planejamento/plano.md) organiza o trabalho; as [issues](https://github.com/levy3497/Cry-Less-Engine/issues) e os pull requests registram mudanças em andamento.

## Disponível na branch principal

- Build Rust e CI em Windows e Linux.
- Janela e renderização 3D básica, cenas JSON e captura de quadros.
- Sessão local via CLI e MCP para executar e inspecionar cenas.
- [It Was Right There](../games/it-was-right-there/README.md), jogo de referência com replay sem janela.

Essas entregas validam partes do núcleo. Não demonstram suporte geral de produção, desempenho em hardware físico ou cobertura de outros gêneros.

## Prioridade: consolidar a base

Manter builds reproduzíveis, contratos claros e regressões para sessão, desenho, entrada, captura e replay. A cobertura gráfica em Linux da CI usa renderização por software; não generalizar para placas físicas.

## T6 encerrada no escopo inicial

A [T6](../historico/t6-apresentacao.md) levou a resolução de abertura à CLI, à sessão JSON e ao MCP. A janela passou a acompanhar o tamanho físico, retomar a apresentação preservando a partida e alternar tela cheia. O jogo de referência recebeu feedback visual e sonoro de vitória, além de ajustes de sombra, iluminação e materiais. Os dois ensaios com agentes foram executados e a coleta local de desempenho ficou disponível no [tutorial de analytics](../guias/analytics.md).

## Próximo ciclo proposto

A sequência abaixo organiza o trabalho futuro por subsistema. Cada PR usa `subsistema/tipo/assunto`, começa com uma fixture pequena e entra primeiro em `next`. A promoção à `main` continua separada.

| Ordem | Subsistema e branch de exemplo | Critério de aceite | Dependência |
|---|---|---|---|
| 1 | Física — `physics/feat/colisores-por-entidade` | Fixture de chão, parede, rampa e dois corpos. Alterar um collider muda contato e movimento; reset e lotes 1/2/60 produzem estado equivalente | Primeiro fixar unidades, limites e resposta. Começar por colisores simples, sem física rígida |
| 2 | Simulação — `simulation/feat/eventos-com-cursor` | Consultar eventos ordenados por cursor; testar lotes vazios, vários eventos, reset e consulta repetida | Definir retenção e limite da fila sem quebrar `game.action` |
| 3 | Render — `render/feat/materiais-locais` | O padrão UV acompanha a malha ao transladar; testar piso desligado e combinações de sombras | Migrar presets da rua para dados e retirar coordenadas específicas do shader |
| 4 | Animação — `assets/feat/multiplos-clipes` | Duas entidades tocam clips e fases independentes; pausa, reset e repouso reproduzíveis | Verificar suporte no importador isolado e rejeitar explicitamente o que não for suportado |
| 5 | Áudio — `audio/feat/cues-configuraveis` | Dois cues distintos, silêncio sem configuração, pausa ao perder foco e eventos estáveis em lotes distintos | Separar evento de áudio do arquivo reproduzível; headless não abre dispositivo |
| 6 | MCP — `mcp/test/paridade-de-projetos` | Nos três papéis, cobrir schemas, erros, revisão concorrente, timeout, resposta perdida e permissões | Atualizar junto com cada contrato público anterior |
| 7 | Desempenho — `perf/test/medir-fases-de-render` | Repetições em 1k/10k/100k medem CPU, GPU, captura e memória por fase | Comparações pareadas; resultados descrevem a máquina testada |

### Ordem de execução

1. Abrir uma issue por etapa com estado inicial, ação, resultado esperado e controle negativo.
2. Dividir etapas independentes em PRs curtos e nomeados pelo subsistema.
3. Integrar uma capacidade por vez em `next`; corrigir regressões antes da próxima.
4. Promover uma série estável à `main` por PR, e sincronizar `main` de volta a `next`.
5. Registrar ADR quando uma decisão alterar contrato público.

O primeiro recorte recomendado é colisão configurável para objetos simples e superfícies. O contato da caminhada serve de referência. Não pressupõe física rígida ou composição simultânea de controladores.

### Decisões a registrar nas issues

- Formas e unidades de collider para o primeiro projeto.
- Retenção, cursor e limite dos eventos.
- Se materiais procedurais bastam antes de introduzir texturas.
- Clips e transições necessários ao primeiro projeto animado.
- Se um cue identifica somente um evento ou também um recurso de áudio.

A resposta acompanha a issue antes de mudar APIs. O [plano de validação](../planejamento/plano.md#validações-do-próximo-ciclo) continua a reger os ensaios de tela, captura e desempenho da T6.
## Em avaliação

Persistência de projetos, importação de conteúdo, física, animação, áudio e scripting exigem contratos próprios. Não há prazo ou compromisso de implementação publicado.
