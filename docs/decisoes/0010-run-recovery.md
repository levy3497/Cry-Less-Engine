# 0010 — Recuperação de execução e publicação de captura

> **Estado da implementação:** A referência vigente de desenho e captura está em [renderização](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/renderizacao.md).

Aceito em 19/12/2026 na T5-08.

## Contexto

Uma falha transitória da superfície encerrava a execução. A escrita de uma captura podia deixar um PPM parcial no destino final. Uma engine bloqueada mantinha a sessão MCP ocupada depois que o cliente parava de esperar. IDs repetidos após reconexão podiam atingir uma nova execução.

## Decisão

- Adiar o quadro em `Timeout` e `Occluded` e tentar reconfigurar uma vez em `Outdated`. Encerrar a execução em falha terminal e preservar a cena enquanto o processo estiver disponível.
- Compartilhar o prazo de 10 segundos entre o pedido de quadro e a leitura de captura em sessão. Publicar a captura completa com um link físico de um temporário do mesmo diretório.
- Responder ao timeout MCP após 30 segundos. Depois de 60 segundos sem resposta, encerrar o filho e avisar que o resultado é desconhecido e a cena residente foi perdida. Uma reconexão é explícita.
- Devolver IDs de execução opacos com um componente da sessão, evitando reaproveitamento entre conexões. Distinguir EOF normal de falha do transporte na saída do processo Rust.

## Alternativas e consequências

Manter a espera indefinidamente preservaria o processo, mas bloquearia toda operação seguinte. Repetir automaticamente uma mutação arriscaria duplicar seus efeitos. O prazo externo estabelece um limite e exige restaurar a cena a partir de uma cópia. Em sessão direta, um bloqueio nativo ainda exige supervisão pelo chamador.

Renomear diretamente pode substituir um arquivo existente. O link físico publica sem substituir e requer suporte do sistema de arquivos. A conclusão é atômica no namespace. O contrato de captura não inclui sincronização durável em disco.

## Verificação

Injetar os estados de superfície, falhas de mapa, atraso de callback, fechamento e gravação parcial. Verificar EOF, pipe quebrado, ID obsoleto e a parada do subprocesso sem resposta. Reavaliar a política quando houver persistência de cena ou isolamento do renderer. Veja o [contrato de recuperação](../historico/t5-malhas-e-replay.md#t5-08--falhas-em-desenho-captura-e-transporte).
