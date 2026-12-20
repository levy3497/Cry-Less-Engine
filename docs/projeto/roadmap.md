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

## Próximo ciclo

As próximas entregas ampliarão a matriz de proporções e a validação em hardware físico, repetirão a coleta de captura em modo release no hardware de referência e prepararão diagnósticos comparáveis para agentes. Os critérios ficaram no [plano de validação](../planejamento/plano.md#validações-do-próximo-ciclo).

## Em avaliação

Persistência de projetos, importação de conteúdo, física, animação, áudio e scripting exigem contratos próprios. Não há prazo ou compromisso de implementação publicado.
