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

## Próxima etapa proposta

A [T6](T6.md) propõe começar pela resolução de abertura e pela consistência entre janela, projeção e captura. Redimensionamento e escala de interface constituem uma mudança separada. Mudanças de apresentação, áudio e observabilidade dependem de casos funcionais e revisão.

## Em avaliação

Persistência de projetos, importação de conteúdo, física, animação, áudio e scripting exigem contratos próprios. Não há prazo ou compromisso de implementação publicado.
