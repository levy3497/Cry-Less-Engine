# ADR 0005 — Sessão local de projetos e execuções

> **Estado da implementação:** O protocolo atual inclui papéis, catálogo, eventos e consultas seletivas. Consulte [MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) antes de usar as operações originais.

- **Estado:** Aceito
- **Data:** 2026-12-18

## Contexto

O [ADR 0004](0004-scene-state.md) permite editar e renderizar uma cena por processo. A [prova de conceito](../historico/prova-de-conceito.md) exige consultar quadros sucessivos e recuperar erros durante a mesma execução.

## Decisão

Adicionar `cryless session` com JSON por linha em stdin e stdout. O operador escolhe o diretório do projeto e o destino das capturas ao iniciar o processo. O agente controla o estado em memória por IDs. Manter o desenho e as mutações na thread principal, sem bloquear a janela à espera de entrada. Preservar os comandos atuais.

O adaptador opcional em `tools/mcp` usa o SDK oficial de MCP para Node.js e Zod. Cada cliente inicia um processo da engine e mantém a sessão aberta via stdio. O SDK cuida da negociação, descoberta e validação de argumentos. Rust mantém a validação do estado, os diagnósticos e o controle da janela. O contrato de ferramentas está no [guia MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

Uma thread de entrada e saída encaminha um pedido por vez por canais limitados. A thread principal chama `pump_app_events` do winit durante a execução e aguarda pedidos quando não há janela. A mesma instância do loop atende reinícios. O renderer recebe o estado validado na criação, sem copiar a lógica de validação do modo em lote.

## Alternativas

Invocações independentes da CLI perdem o estado entre consultas. Um serviço HTTP ou socket local exige gerenciar descoberta, permissões e ciclo de vida de outro endpoint. Implementar JSON-RPC manualmente aumentaria a superfície de manutenção. Integrar um SDK ao binário principal acoplaria a distribuição do runtime ao protocolo do agente.

## Consequências

O cliente deve manter o processo e os pipes abertos. Um pedido em trânsito simplifica a ordem das respostas, mas uma captura lenta pode atrasar comandos posteriores. A sessão não isola o operador do sistema de arquivos. Delimitar entradas, evitar sobrescrita e testar desconexões são requisitos do contrato. Só o adaptador exige Node.js. Clientes Linux que filtram o ambiente precisam encaminhar os dados da sessão gráfica. A espera por redesenho e a leitura da GPU têm limites próprios, que não interrompem um driver bloqueado dentro de uma chamada nativa.

## Reavaliação

O [contrato de sessão](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) documenta recuperação, reinício e uso do adaptador. Reavaliar se for necessário atender clientes simultâneos ou interromper operações em andamento.
