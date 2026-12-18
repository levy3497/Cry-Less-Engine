# Contribuindo

Este projeto está no estágio de especificação. O objetivo desta política é manter as próximas mudanças compreensíveis para pessoas e agentes de IA.

## Antes de propor uma mudança

1. Leia [README.md](README.md), [docs/PROJECT.md](docs/PROJECT.md) e [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).
2. Confira as decisões e pendências em [docs/adr](docs/adr/README.md).
3. Verifique se a proposta altera uma decisão já registrada. Mudanças arquiteturais devem incluir ou atualizar um ADR.
4. Descreva o problema e o critério observável de conclusão antes de propor uma implementação.

## Princípios para mudanças

- Não transforme recomendações antigas em decisões aprovadas sem registrar a escolha.
- Não alegue que a engine compila, roda ou atinge desempenho sem evidência reproduzível.
- Prefira alterações pequenas, com objetivo e escopo claros.
- Evite adicionar módulos vazios apenas para antecipar uma estrutura futura.
- Não introduza dependências sem comparar manutenção, licença, portabilidade, desempenho e custo de substituição.
- Preserve a separação entre ferramentas de desenvolvimento e runtime.
- Trate ferramentas de agentes como uma interface pública, validada e documentada.

## Código e validação

Quando houver código, cada mudança deve indicar como foi validada. Use testes, builds, benchmarks e inspeções visuais adequados ao escopo; registre comandos, ambiente e resultados relevantes. Não esconda falhas conhecidas.

## Pull requests

Preencha o modelo do pull request. Inclua links para requisitos e ADRs relacionados. Mudanças em contratos entre módulos devem identificar consumidores e impacto de compatibilidade.

A licença atual do repositório é MIT. Contribuições devem ser compatíveis com essa licença.
