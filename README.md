# Unreal-t

**Less engine. More game.**

Uma engine de jogos generalista, planejada em Rust e concebida para que agentes de IA possam criar, executar, inspecionar e melhorar jogos por meio de ferramentas estruturadas.

> **Estado atual:** planejamento e especificação. Este repositório ainda não contém uma engine implementada nem resultados de desempenho.

## Objetivos

- Dar prioridade a interfaces que agentes possam operar sem depender de um editor visual.
- Manter baixo e mensurável o uso de RAM, VRAM, CPU e GPU.
- Separar o runtime do jogo das ferramentas de desenvolvimento.
- Manter uma arquitetura modular, com dependências externas escolhidas por justificativa técnica.
- Validar a generalidade com jogos de gêneros diferentes, incluindo um cenário voxel.

## Decisões de base

- Rust é a linguagem principal planejada.
- Windows e Linux são as plataformas-alvo.
- Bibliotecas externas são permitidas quando forem tecnicamente justificáveis.
- Assembly está fora do escopo atual.
- O foco não é construir um editor tradicional primeiro.
- Voxel é um caso de validação, não a finalidade exclusiva da engine.

## Documentação

- [Visão do projeto](docs/PROJECT.md)
- [Requisitos](docs/REQUIREMENTS.md)
- [Arquitetura proposta](docs/ARCHITECTURE.md)
- [Renderização](docs/RENDERING.md)
- [Orçamento de memória](docs/MEMORY_BUDGET.md)
- [Ferramentas para agentes](docs/AI_SYSTEM.md)
- [Animação](docs/ANIMATION.md)
- [Plataformas](docs/PLATFORM.md)
- [Benchmarks](docs/BENCHMARKS.md)
- [Roadmap proposto](docs/ROADMAP.md)
- [Registros de decisão](docs/adr/README.md)
- [Como contribuir](CONTRIBUTING.md)

## Nomes e licença

O repositório usa atualmente o nome **Unreal-t**. O documento de planejamento de origem usa **Unrealn't Engine**. O nome público e a identidade visual permanecem provisórios até a revisão apropriada.

A licença presente no repositório é MIT. Consulte [LICENSE](LICENSE).

## Como ler esta documentação

Cada item deve ser entendido como uma decisão registrada, uma proposta ou uma questão aberta. Recomendações técnicas não são escolhas aprovadas. Veja [PROJECT.md](docs/PROJECT.md) e [ROADMAP.md](docs/ROADMAP.md) para o estado e os critérios de conclusão.

Não há código executável nem instruções de build neste estágio.
