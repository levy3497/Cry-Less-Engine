# 0030 — Observar a execução por texto

> **Estado da implementação:** Integrada. A consulta textual seletiva é o caminho de observação de estado; aparência visual requer captura.

Estado original: Proposta, 2026-12-22. Complementa 0012 e 0029.

## Contexto

Para saber o que estava na tela, um agente precisava de capturas. Elas custam muitos tokens em sessão longa e não existem sem janela.

## Decisao

Uma operação nova, `run.describe`, e o campo `texts` nas respostas de jogo. O contrato está em [MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#o-que-está-na-tela-sem-captura).

- A projeção repete, em CPU, a câmera do shader sobre o estado apresentado. Não precisa de adaptador gráfico.
- Os avisos são calculados pela engine, para o agente não ter de deduzir.
- A lista é paginada e pode trazer só o que mudou. A sessão guarda apenas a última descrição.

## Compatibilidade

Aditivo: operação nova e um campo novo nas respostas de jogo. Um consumidor que recuse campos desconhecidos precisa aceitar `texts`.

## Alternativas consideradas

- Ler de volta um buffer de IDs da GPU: resolveria oclusão, mas exige adaptador e um passe a mais.
- Pôr tudo em `run.state`: a resposta já leva a cena inteira e ficaria maior.

## Limites

Sem oclusão, sem iluminação e, em malhas com esqueleto, só a pose de repouso.
