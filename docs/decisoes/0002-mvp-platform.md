# ADR 0002 — Plataforma, renderização e fronteiras do MVP

> **Estado da implementação:** A implementação atual de CLI e MCP, catálogo, simulação e importação está descrita em [arquitetura](../projeto/arquitetura.md). As fronteiras de plataforma continuam válidas; questões da decisão original já resolvidas não são backlog.

- **Estado:** Aceita
- **Data:** 2026-12-18
- **Autoridade:** o mantenedor delegou as decisões técnicas ao agente. Para essas decisões, o registro fundamentado em ADR substitui a etapa de aprovação humana do item 9 do [ADR 0001](0001-project-principles.md). A delegação não autoriza commits ou publicação.

## Contexto

A [prova de conceito](../historico/prova-de-conceito.md) exige uma cena observável por agentes em Windows e Linux. Wayland nativo e X11 são alvos de validação independentes. Precisamos identificar a conexão e o dispositivo efetivos e explicar falhas de inicialização mesmo sem janela.

## Decisão

- Usar Rust, winit 0.30.13 para janelas e eventos, wgpu 31.0.1 para desenho e leitura de texturas e WGSL para shaders. São as versões iniciais verificadas no [experimento](../historico/prototipos/wgpu-window/README.md).
- Validar Vulkan nos dois sistemas e D3D12 no Windows. No Linux, habilitar Wayland nativo com carregamento dinâmico e X11. Preferir Wayland quando ambas as conexões estiverem disponíveis. Verificar o tipo de conexão aberto pela janela. XWayland não satisfaz o teste de Wayland.
- Incluir nos resultados de execução o sistema de janelas, o backend, o nome e o tipo do adaptador. Falhas devem ter código, causa e ação. Preservar linha e coluna quando o compilador de shaders as fornecer. Evitar expor caminhos privados ao exportar diagnósticos.
- Começar com um pacote Rust na fundação. Criar módulos conforme houver implementação. A camada de plataforma possui janela e eventos. A renderização possui superfície, dispositivo, pipelines e leitura da imagem. O runtime mantém identidade e estado da cena. As ferramentas traduzem operações e resultados estruturados sem expor tipos de winit ou wgpu. O runtime não depende do transporte do agente.

## Alternativas e consequências

Uma biblioteca integrada reduziria o código inicial de janela e desenho. Com winit e wgpu, a engine separa eventos, backend e renderização e pode emitir erros estruturados de janela, dispositivo e shader. O custo é integrar mais dependências e controlar superfície e leitura de buffers.

Os testes cobriram Windows e Linux virtualizado. A captura é de uma textura paralela. Os testes não garantem apresentação correta em todos os compositores nem desempenho em Linux real. Reavaliar diante de falhas reproduzíveis em hardware, limitações de diagnóstico ou medições de recursos. Repetir com GPU Linux quando houver acesso.

## Implementação

A [documentação de renderização](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/renderizacao.md) descreve o desenho e a captura do runtime. A seleção de backend não representa garantia de compatibilidade com todo dispositivo.

## Em aberto

Versões mínimas de sistema e drivers, fallback entre APIs, recuperação de perda de dispositivo, ECS, scripting, formatos de projeto e assets, transporte CLI/API/MCP e divisão futura de crates. O contrato local de diagnóstico não fixa o protocolo de edição de cenas.
