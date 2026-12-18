# Cry Less Engine

**Less engine. More game.**

**[Comece aqui — baixar, instalar e conectar seu agente via MCP](docs/GETTING_STARTED.md)** · [Referência das ferramentas](docs/MCP.md)

Uma engine de jogos generalista, em desenvolvimento em Rust e concebida para que agentes de IA possam criar, executar, inspecionar e melhorar jogos por meio de ferramentas estruturadas.

> **Estado atual:** a primeira cena 3D já executa com câmera orbital e captura. Agentes já podem editar [cenas por JSON](docs/SCENES.md) e consultar o estado sem GPU. O [adaptador MCP local](docs/MCP.md) abre um projeto mínimo, cria uma cena e permite executar, consultar, capturar e parar o jogo.

## Natureza do projeto

A Cry Less Engine é um projeto **open-source**, desenvolvido publicamente e aberto a contribuições. A licença atual é MIT; consulte [LICENSE](LICENSE) para os termos. O nome e a identidade visual são próprios do projeto, que não é afiliado nem endossado pela Epic Games.

## Objetivos

- Dar prioridade a interfaces que agentes possam operar sem depender de um editor visual.
- Manter baixo e mensurável o uso de RAM, VRAM, CPU e GPU.
- Separar o runtime do jogo das ferramentas de desenvolvimento.
- Manter uma arquitetura modular, com dependências externas escolhidas por justificativa técnica.
- Validar a generalidade com jogos de gêneros diferentes, incluindo um cenário voxel.

## Decisões de base

- Rust é a linguagem principal.
- Windows e Linux são as plataformas-alvo.
- Bibliotecas externas são permitidas quando forem tecnicamente justificáveis.
- Assembly está fora do escopo atual.
- O foco não é construir um editor tradicional primeiro.
- Voxel é um caso de validação, não a finalidade exclusiva da engine.

## Desenvolvimento

Abra a janela com `cargo run --locked -- scene` ou gere uma captura com `cargo run --locked -- scene --frames 3 --capture orbit.ppm`. Execute `cargo run --locked -- info` para consultar a versão e a plataforma. O [guia de desenvolvimento](docs/DEVELOPMENT.md) descreve a preparação, os testes e a [CI](.github/workflows/ci.yml) para Windows e Linux, incluindo Wayland nativo e X11.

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

## Estado e decisões

Cada item deve ser entendido como decisão registrada, proposta ou questão aberta. Recomendações técnicas não são escolhas aprovadas. Veja [PROJECT.md](docs/PROJECT.md) e [ROADMAP.md](docs/ROADMAP.md) para o estado e os critérios de conclusão.

Consulte o [checklist](tasks/todo.md) para acompanhar as entregas e as verificações pendentes.
