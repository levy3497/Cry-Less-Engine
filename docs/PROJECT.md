# Projeto

## Visão

Construir a **Cry Less Engine**, uma engine de jogos generalista, predominantemente em Rust, cuja arquitetura permita que agentes de IA criem e alterem projetos, executem jogos, inspecionem resultados, entendam falhas e iterem com validação.

O projeto é **open-source** e desenvolvido publicamente. A licença atual do repositório é MIT. A identidade do projeto é própria e não indica afiliação ou endosso pela Epic Games.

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
- Especializar a engine exclusivamente em voxel.
- Escrever Assembly antes de haver gargalo medido.
- Criar toda a infraestrutura de orquestração de IA antes de validar uma interface mínima.

## Papéis

- **Pessoa responsável pelo projeto:** define objetivos e aprova mudanças estratégicas ou trocas de tecnologias fundamentais.
- **Contribuidores:** podem propor e implementar mudanças conforme [CONTRIBUTING.md](../CONTRIBUTING.md), respeitando contratos e registros de decisão.
- **Agentes:** podem implementar, testar e revisar tarefas delimitadas, respeitando contratos e registros de decisão.
- **IA coordenadora:** proposta para esclarecer requisitos, planejar tarefas e revisar resultados; modelo e orquestrador não foram escolhidos.

## Decisões registradas como base

- Rust é a linguagem principal.
- Windows e Linux são plataformas-alvo.
- Bibliotecas externas são permitidas quando justificadas.
- Assembly está fora do escopo atual.
- O runtime deve ser separado das ferramentas de desenvolvimento.
- Voxel é um benchmark possível, não a finalidade exclusiva.
- A eficiência deve ser medida; não há metas numéricas aprovadas.
- O projeto é open-source sob licença MIT, conforme o arquivo [LICENSE](../LICENSE).

## Propostas e questões abertas

O [ADR 0002](adr/0002-mvp-platform.md) aprova winit, wgpu e WGSL para o MVP. A escolha do ECS, scripting, formatos de assets, pipeline gráfico, orçamento de recursos, agentes e orquestrador continua aberta.

## Estado do repositório

A [fundação Rust](DEVELOPMENT.md) executa diagnósticos estruturados. O [experimento gráfico](../experiments/t02-wgpu/README.md) continua separado do runtime. A [cena Orbit](DEVELOPMENT.md#cena-orbit) faz parte do executável. O [runtime mínimo](SCENES.md) recebe cenas e edições por JSON. A [sessão local](MCP.md) abre projetos mínimos por CLI e MCP. Benchmarks seguem pendentes.

O nome do projeto é **Cry Less Engine**. A marca e a identidade visual devem permanecer próprias e não sugerir afiliação com outras empresas ou produtos.
