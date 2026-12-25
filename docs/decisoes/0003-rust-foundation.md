# ADR 0003 — Fundação Rust e diagnóstico local

> **Estado da implementação:** O executável permanece na raiz; o workspace agora inclui o importador WASM, conforme [0013](0013-import-isolation.md).

- **Estado:** Aceita
- **Data:** 2026-12-18

## Contexto e decisão

A T1.1 precisa de um executável testável em Windows e Linux antes de inicializar gráficos. Aplicar o [ADR 0002](0002-mvp-platform.md) com um único pacote Rust 2024 na raiz, lockfile versionado e [contrato local de diagnóstico](../guias/desenvolvimento.md). Os experimentos ficam independentes. A configuração inicial usa argumentos do processo. Resultados e logs ocupam canais separados.

## Alternativas e consequências

Usar a biblioteca padrão para argumentos e códigos de saída. O único comando não justifica um framework de CLI ou um sistema de configuração. Para JSON, adotar serde_json 1, MIT ou Apache-2.0, já usado nos protótipos e verificado nos dois alvos. Manter a serialização no limite do processo permite substituir a biblioteca sem afetar o runtime. Escrever JSON manualmente evitaria dependências, mas exigiria manter escape e validação próprios. O custo adicional inclui dependências transitivas e alocações por resposta, fora do ciclo de quadros.

Reavaliar a organização quando aparecer uma segunda aplicação ou uma fronteira reutilizável. Reavaliar o formato antes da interface de cenas. A escolha de adaptador gráfico deve considerar capacidades e diagnósticos, sem filtro por fabricante.
