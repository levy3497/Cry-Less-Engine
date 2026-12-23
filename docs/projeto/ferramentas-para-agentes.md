# Ferramentas para agentes

A CLE trata a interface para agentes como parte da engine. Um agente consegue criar um projeto, observar sua execução e corrigir dados sem navegar manualmente em uma interface gráfica nem alterar regras do runtime.

## O fluxo atual

1. Criar ou abrir o projeto pela CLI e pelo MCP. Consultar as capacidades e os limites do processo.
2. Ler somente os objetos necessários por ID ou página. Usar o formato compacto de formas, modelos e valores padrão.
3. Aplicar uma edição com a revisão observada. A resposta é um delta e a validação é transacional.
4. Executar a cena por comandos, automaticamente ou pelo teclado. A simulação headless avança o tempo sem depender de janela.
5. Consultar estado, eventos com cursor, descrição textual do quadro e erros estruturados. A descrição textual é a primeira escolha para regras de jogo. Usar captura quando a pergunta depende de aparência.
6. Persistir uma cena parada ou reabrir a partir de dados. Repetir os testes e entregar evidência independente.

Veja o [guia curto](../guias/agentes.md), o [esquema](../referencia/cena.schema.json) e a [referência MCP](../referencia/mcp.md) para os argumentos e as operações exatas.

## Princípios

- Contexto pequeno: selecionar entidades e intervalos, consultar deltas, não reenviar toda a geometria a cada alteração.
- Contrato explícito: revisão, IDs, diagnóstico e erros acionáveis; não repetir mutações depois de timeout sem conferir o estado.
- Autonomia limitada: papéis são definidos pelo operador, e assets entram por catálogo e importador isolado. O processo nativo conserva a autoridade da conta de execução.
- Evidência: comparar invariantes, entradas e estados. GPU/áudio físico têm verificação própria. A projeção textual não calcula oclusão ou iluminação.
- Colaboração: branch própria e escopo de escrita claro; agir sobre dados quando a capacidade existe. PRs de desenvolvimento para `next`.

Os [ensaios de regressão](../validacao/ensaios-com-agentes.md) definem um método para comparar alterações. O [roadmap](roadmap.md) registra o que ainda precisa de trabalho. Não há orquestrador obrigatório ou dependência de um modelo específico.
