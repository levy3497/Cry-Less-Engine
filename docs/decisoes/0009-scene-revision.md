# 0009 — Revisão da cena em memória

> **Estado da implementação:** A leitura por ID e o retorno delta ampliam esse contrato no [0043](0043-read-and-edit-parts.md).

Aceito no controle de estabilização T1–T5.

## Contexto

A sessão permite recriar uma cena com o mesmo ID após liberar a anterior. Quando o cliente repete uma liberação cuja resposta se perdeu, o ID da cena sozinho identifica também a substituta.

## Decisão

`scene.create` devolve uma revisão opaca para cada instalação bem-sucedida. `scene.state` devolve a revisão e o estado, mesmo com a execução parada. `scene.release` exige `expected_revision` e só remove a cena parada correspondente. Ausência ou divergência preserva a cena residente. A revisão vale no contexto da sessão e funciona como verificação de concorrência.

## Alternativas e consequências

Proibir a reutilização de IDs exigiria manter histórico de tombstones. Usar o ID do pedido para deduplicar exigiria cache de respostas e garantias de entrega que a sessão atual não oferece. A revisão adiciona um argumento obrigatório à liberação. Clientes existentes devem obtê-lo pela criação ou pela consulta. A consulta transmite a cena completa.

## Verificação

Crie, libere e recrie com o mesmo ID. Repita a liberação antiga e verifique que a revisão e os assets da substituta continuam disponíveis. Libere usando a revisão atual. O teste de edição atômica com revisão esperada está em [tests/session.rs](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/tests/session.rs).
