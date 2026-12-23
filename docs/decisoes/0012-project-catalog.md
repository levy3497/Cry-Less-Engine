# 0012 — Leitura do catálogo local de projeto

> **Estado da implementação:** Integrada no catálogo atual. O isolamento do decodificador e os contratos de salvamento estão no [0013](0013-import-isolation.md) e na [referência MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md).

Proposta original de 20/12/2026.

## Contexto

O manifesto de projeto pode indicar arquivos. Um nome relativo dentro da raiz pode compartilhar um arquivo físico com um nome em outro diretório. A normalização do caminho não determina a quantidade de links físicos.

## Decisão

O operador escolhe uma raiz local confiável. O manifesto do esquema 1 continua válido. O esquema 2 exige uma lista de até 256 assets, IDs únicos, caminhos relativos distintos sob assets/ e versões positivas. Limites iniciais de entrada são 64 KiB para o manifesto, 16 MiB por asset e 64 MiB para a soma dos arquivos do catálogo. São limites de bytes de entrada. Os formatos decodificados precisam de orçamento próprio.

Abertura relativa ao diretório, rejeição de componentes ambíguos e de links simbólicos, verificação do arquivo regular e contagem de links no mesmo arquivo aberto antes e depois da leitura. Exigir exatamente um link inclusive no manifesto. Falha de consulta ou mudança de tamanho interrompe a operação. Publicar o catálogo completo apenas ao fim. A listagem expõe ID, versão e tamanho.

## Alternativas e limites

A canonicalização isolada deixa uma janela entre verificar e abrir. cap-std 4.0.3 (opção MIT) fornece abertura relativa ao diretório em Windows e Linux com custo de dependências transitivas. No Windows, winapi-util 0.1.11 (opção MIT) permite consultar o identificador aberto sem código unsafe local. No Unix a biblioteca padrão fornece nlink. As duas consultas acrescentam trabalho na carga, fora do desenho. A substituição dessas dependências fica localizada em project.rs.

Uma pasta que usa links físicos para deduplicar dados precisa de cópias independentes. A contagem não comprova a origem dos bytes nem impede modificações concorrentes com o mesmo tamanho. Para conteúdo não confiável é necessário isolar a importação com permissões próprias. Não conceder escrita concorrente a processos não confiáveis. A política de leitura não cobre automaticamente futuras operações de salvamento.

## Verificação

Os testes de sessão catalog_rejects_files_with_multiple_links e manifest_rejects_shared_file_before_opening_project exigem recusa antes da publicação e sucesso após remoção do segundo nome. Repetir em Windows e Linux.
