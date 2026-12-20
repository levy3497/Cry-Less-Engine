# Roadmap da Cry Less Engine

A Cry Less Engine está em alfa inicial. O [plano de execução](../tasks/plan.md) organiza o trabalho; as [issues](https://github.com/levy3497/Cry-Less-Engine/issues) e os pull requests registram mudanças em andamento.

## Disponível na branch principal

- Build Rust e CI em Windows e Linux.
- Janela e renderização 3D básica, cenas JSON e captura de quadros.
- Sessão local via CLI e MCP para executar e inspecionar cenas.
- [It Was Right There](games/it-was-right-there/README.md), jogo de referência com replay sem janela.

Essas entregas validam partes do núcleo. Não demonstram suporte geral de produção, desempenho em hardware físico ou cobertura de outros gêneros.

## Prioridade: consolidar a base

Manter builds reproduzíveis, contratos claros e regressões para sessão, desenho, entrada, captura e replay. A cobertura gráfica em Linux da CI usa renderização por software; não generalizar para placas físicas.

## T6 em andamento

A primeira entrega da [T6](T6.md) levou a resolução de abertura à CLI, à sessão JSON e ao MCP. Na [T6-04](T6.md#t6-04--redimensionamento-dpi-e-retomada), a janela passou a acompanhar o tamanho físico durante a execução e a retomar a apresentação preservando o estado. As próximas entregas avaliarão apresentação, áudio e observabilidade com casos funcionais e revisão.

## Em avaliação

Persistência de projetos, importação de conteúdo, física, animação, áudio e scripting exigem contratos próprios. Não há prazo ou compromisso de implementação publicado.
