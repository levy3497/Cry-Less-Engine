# ADR 0002 — Plataforma, renderização e fronteiras do MVP

- **Estado:** Aceita
- **Data:** 2026-12-18
- **Autoridade:** o mantenedor delegou as decisões técnicas ao agente. Para essas decisões, o registro fundamentado em ADR substitui a etapa de aprovação humana do item 9 do [ADR 0001](0001-project-principles.md). A delegação não autoriza commits ou publicação.

## Contexto

A [prova de conceito](../PROOF_OF_CONCEPT.md) exige uma cena observável por agentes em Windows e Linux. Wayland nativo e X11 são alvos de validação independentes. Precisamos identificar a conexão e o dispositivo efetivos e explicar falhas de inicialização mesmo sem janela.

## Decisão

- Usar Rust, winit 0.30.13 para janelas e eventos, wgpu 31.0.1 para desenho e leitura de texturas e WGSL para shaders. São as versões iniciais verificadas no [experimento](../../experiments/t02-wgpu/README.md).
- Validar Vulkan nos dois sistemas e D3D12 no Windows. No Linux, habilitar Wayland nativo com carregamento dinâmico e X11. Preferir Wayland quando ambas as conexões estiverem disponíveis. Verificar o tipo de conexão aberto pela janela. XWayland não satisfaz o teste de Wayland.
- Incluir nos resultados de execução o sistema de janelas, o backend, o nome e o tipo do adaptador. Falhas devem ter código, causa e ação. Preservar linha e coluna quando o compilador de shaders as fornecer. Evitar expor caminhos privados ao exportar diagnósticos.
- Começar com um pacote Rust na fundação. Criar módulos conforme houver implementação. A camada de plataforma possui janela e eventos. A renderização possui superfície, dispositivo, pipelines e leitura da imagem. O runtime mantém identidade e estado da cena. As ferramentas traduzem operações e resultados estruturados sem expor tipos de winit ou wgpu. O runtime não depende do transporte do agente.

## Alternativas e consequências

O [miniquad com OpenGL](../T0.2.md) simplificou o primeiro desenho, mas entrou em panic sem servidor X11. A captura testada também exigiu OpenGL direto e unsafe. Com winit e wgpu conseguimos reportar falhas de janela, dispositivo e shader. O custo é integrar mais dependências, gerenciar a superfície e sincronizar a leitura de buffers. OpenGL via wgpu falhou na VM com softpipe e fica fora da base do MVP. Manter apenas X11 excluiria sessões Wayland sem XWayland.

Os testes usaram uma iGPU física no Windows e CPU no Linux. A captura é de uma textura paralela. Os testes não garantem apresentação correta em todos os compositores nem desempenho em Linux real. Reavaliar diante de falhas reproduzíveis em hardware, limitações de diagnóstico ou medições de recursos. Repetir com GPU Linux quando houver acesso.

## Aplicação na T2.1

A cena embutida usa somente Vulkan e D3D12. No Windows e no X11 usa apresentação FIFO. No Wayland preserva o modo inicial oferecido pela superfície. Nos testes com Weston 10, esperar um callback adicional de quadro ou forçar FIFO impediu a sequência de quadros de terminar. O ciclo solicita o próximo desenho após cada apresentação e delega a sincronização à superfície. Reavaliar com compositores e GPUs físicos, especialmente uso de CPU com a janela ociosa.

A inicialização usa pollster 0.4 (MIT ou Apache-2.0), já exercitado nos dois sistemas, para aguardar futuros de wgpu sem introduzir um executor assíncrono geral. O bloqueio durante a inicialização e na leitura da captura limita a responsividade. Reavaliar se a execução exigir atendimento simultâneo a comandos. A saída JSON segue o [ADR 0003](0003-rust-foundation.md).

## Em aberto

Versões mínimas de sistema e drivers, fallback entre APIs, recuperação de perda de dispositivo, ECS, scripting, formatos de projeto e assets, transporte CLI/API/MCP e divisão futura de crates. O contrato local de diagnóstico não fixa o protocolo de edição de cenas.
