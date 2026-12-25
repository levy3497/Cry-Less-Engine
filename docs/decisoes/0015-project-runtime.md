# 0015 — Conteúdo, comandos e recursos de projeto

> **Estado da implementação:** O jogo de grade e seu comando de replay foram retirados pelo [0031](0031-remove-grid-game.md). As extensões atuais de conteúdo incluem [0022](0022-autonomous-playback.md), [0027](0027-startup-snapshot.md), [0041](0041-reusable-models.md) e [0046](0046-scene-change.md).

Contrato inicial integrado em #22. Veja os ADRs seguintes para extensões.

## Contexto

Uma cena visualmente idêntica pode ter regras diferentes. Um projeto sem inicialização precisa abrir vazio em todos os perfis. Comparar um documento inteiro com uma cena de demonstração fazia uma edição de câmera invalidar a partida.

## Decisão

O manifesto escolhe a cena por `startup.snapshot`. A sessão carrega o documento e valida os recursos pelo catálogo do projeto. Uma execução mantém estado transitório separado do documento salvo. A janela ainda recebe uma cópia do estado para apresentação. O encadeamento atual é sessão → simulação → mundo de ações, grade ou caminhada. O módulo de ações depende dos tipos de cena, sem importar winit, wgpu ou CPAL. O apresentador consome transformações, materiais, câmera e eventos.

O contrato inicial oferece ações declarativas sem executar código do projeto. A alternativa de carregar scripts exigiria um modelo adicional de isolamento. O comando antigo de replay lê os arquivos em `examples/games/it-was-right-there` a partir do diretório corrente. A compilação de produção pode ocorrer sem exemplos. Os testes do repositório usam fixtures externas.

## Consequências e verificação

O modo comandado só avança por comandos. O modo híbrido permite teclas físicas na janela. O cliente deve consultar a rodada e o passo após uma alteração concorrente. A sessão continua responsável por autorizações, limites e diagnóstico.

A cena pode referenciar primitivas por ID local. A versão e o SHA-256 vinculam o índice da primitiva à sequência de bytes escolhida. Uma exportação com ordem diferente requer atualizar as referências. O clipe zero continua aceito. O ADR 0020 estende a seleção para múltiplos clipes. O índice das instâncias no shader usa a capacidade da lista de objetos, incluindo uma posição reservada. Mudar o layout exige repetir os testes de captura, profundidade e contagem de bytes.

Verificar com `cargo test --workspace --locked`, `tools/verify-projects.py`, `tools/mcp/roles.test.mjs` e `tools/mcp/scale.test.mjs`. Reavaliar a separação quando outro controlador exigir composição simultânea, quando houver múltiplos clipes ou quando as cópias do documento dominarem o uso de memória.
