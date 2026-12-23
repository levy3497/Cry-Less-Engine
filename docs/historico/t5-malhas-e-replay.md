# Cenas, sessões e jogo de referência

> Registro histórico do ciclo indicado. Os comandos e limites refletem aquela revisão; consulte o [roadmap atual](../projeto/roadmap.md) para o estado da engine.

A branch principal inclui cenas JSON, sessões locais e a partida de referência It Was Right There (removido em 12/2026). Esses recursos validam partes do runtime. Não constituem um pipeline geral de produção de jogos.

## Cenas e malhas

O [esquema de cena](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md) aceita câmera, objetos e listas de triângulos incorporadas ao JSON. Objetos podem compartilhar uma malha. A sessão mantém a cena em memória e permite editar a cena parada com verificação de revisão. Não há importador geral de arquivos, persistência de projeto ou cache global de malhas.

## Controle P0

O formato compacto de triângulos preserva o reenvio da cena dentro dos limites documentados. A CLI, a sessão e o adaptador não substituem a validação da engine. Consulte o [ADR 0007](../decisoes/0007-scene-replay.md) e a [orientação para reenvio](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/cenas.md#continuar-uma-edição-perto-do-limite).

## Controle de consultas e diagnósticos

A sessão oferece consulta resumida para acompanhar o quadro sem transportar toda a geometria. As operações malsucedidas publicam diagnósticos estruturados. Consulte o [contrato MCP](https://github.com/levy3497/Cry-Less-Engine/blob/c6b7a188f6f1cc2894898bb3f2c9d9bbd5ca97ab/docs/referencia/mcp.md#consultas-frequentes-e-diagnósticos) e o [ADR 0008](../decisoes/0008-run-summary.md).

## T5-08 · Falhas em desenho, captura e transporte

Falhas transitórias de superfície têm tratamento limitado. A captura não substitui arquivos existentes e só é publicada após a gravação completa. Após timeout, consulte o estado antes de repetir uma operação. Veja o [ADR 0010](../decisoes/0010-run-recovery.md).

## Verificação funcional

Use o [guia de desenvolvimento](../guias/desenvolvimento.md), os testes do jogo (removido em 12/2026) e o [workflow de CI](../../.github/workflows/ci.yml). Publique apenas casos mínimos, resultados da CI e diagnósticos sanitizados. A cobertura de CI gráfica não é uma certificação de hardware físico.

## Fora do escopo atual

Física geral, animação, áudio, scripting de jogos e importação de assets não são recursos disponíveis nesse fluxo. O [roadmap](../projeto/roadmap.md) distingue prioridades e capacidades futuras.
