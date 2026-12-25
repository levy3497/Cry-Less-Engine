# Contrato da sessão local T4.1

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

Este plano histórico deu origem à sessão local. Para o contrato em vigor, leia o [guia MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md) e o [ADR 0005](../decisoes/0005-local-session.md).

## Contrato da sessão

O processo recebe operações JSON por linha e responde com a correlação do pedido. O operador controla os caminhos locais no início da sessão. Projetos, cenas e execuções são manipulados por ID. O adaptador MCP encaminha operações para o mesmo processo Rust.

## Aceite funcional

- Abrir o projeto de exemplo e criar uma cena válida.
- Rejeitar pedidos inválidos sem perder a sessão.
- Iniciar, consultar, capturar e encerrar uma execução.
- Liberar a cena com a revisão esperada e recuperar o estado após uma resposta perdida.

Consulte os [comandos de desenvolvimento](../guias/desenvolvimento.md) para repetir os testes.
