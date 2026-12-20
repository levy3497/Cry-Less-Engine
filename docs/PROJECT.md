# Projeto

## Visão

Construir a **Cry Less Engine**, uma engine de jogos generalista, predominantemente em Rust, cuja arquitetura permita que agentes de IA criem e alterem projetos, executem jogos, inspecionem resultados, entendam falhas e iterem com validação.

O projeto é **open-source** e desenvolvido publicamente sob a licença MIT. Consulte [LICENSE](../LICENSE) para os termos.

A engine prioriza três objetivos:

1. **Operabilidade por agentes:** APIs, CLI e diagnósticos estruturados.
2. **Eficiência mensurável:** uso responsável de RAM, VRAM, CPU e GPU.
3. **Generalidade modular:** sistemas reutilizáveis para jogos de gêneros diferentes.

## Escopo pretendido

O sistema deverá evoluir para incluir runtime de jogos, cenas, ECS, renderização, assets, física, animação, áudio, gameplay, diagnósticos e ferramentas para automação. A divisão exata em módulos ainda será decidida.

A ferramenta deve permitir que agentes criem e configurem projetos, cenas, objetos, materiais, iluminação, animações e gameplay; executem o jogo; consultem erros e métricas; e usem capturas para avaliar resultados.

## Fora do escopo inicial

- Competir com engines maduras em quantidade de funcionalidades.
- Construir primeiro um editor visual tradicional.
- Restringir a engine a um único gênero.
- Escrever Assembly antes de haver gargalo medido.
- Criar toda a infraestrutura de orquestração de IA antes de validar uma interface mínima.

## Papéis

- **Mantenedor:** [@levy3497](https://github.com/levy3497) define prioridades, avalia mudanças estratégicas e integra PRs pelo [fluxo de contribuição](../CONTRIBUTING.md).
- **Contribuidores:** podem propor e implementar mudanças conforme [CONTRIBUTING.md](../CONTRIBUTING.md), respeitando contratos e registros de decisão.
- **Agentes:** podem implementar, testar e revisar tarefas delimitadas, respeitando contratos e registros de decisão.
- **IA coordenadora:** proposta para esclarecer requisitos, planejar tarefas e revisar resultados; modelo e orquestrador não foram escolhidos.

## Decisões registradas como base

- Rust é a linguagem principal.
- Windows e Linux são plataformas-alvo.
- Bibliotecas externas são permitidas quando justificadas.
- Assembly está fora do escopo atual.
- O runtime deve ser separado das ferramentas de desenvolvimento.

- A eficiência deve ser medida; não há metas numéricas aprovadas.
- O projeto é open-source sob licença MIT, conforme o arquivo [LICENSE](../LICENSE).

## Propostas e questões abertas

O [ADR 0002](adr/0002-mvp-platform.md) aprova winit, wgpu e WGSL para o MVP. A escolha do ECS, scripting, formatos de assets, pipeline gráfico, orçamento de recursos, agentes e orquestrador continua aberta.

## Estado do repositório

O núcleo está em alfa inicial. Windows e Linux são os alvos da build e da CI. A branch principal fornece renderização 3D básica, cenas JSON, sessão local e um [jogo de referência](games/it-was-right-there/README.md). Ferramentas de produção e subsistemas avançados permanecem fora do fluxo atual. Consulte o [roadmap](ROADMAP.md).
