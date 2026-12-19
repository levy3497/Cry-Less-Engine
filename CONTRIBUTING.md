# Contribuindo

A Cry Less Engine está em alfa inicial. As interfaces e os formatos podem mudar enquanto os primeiros jogos validam a engine. Ao alterar um contrato, descreva o impacto nos consumidores e como migrar.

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

Cada mudança deve indicar como foi validada. Use testes, builds, benchmarks e inspeções visuais adequados ao escopo; registre comandos, ambiente e resultados relevantes. Não esconda falhas conhecidas.

## Informações públicas

Issues, pull requests, commits, logs e anexos do GitHub são públicos. Compartilhe a versão da engine, os passos de reprodução e apenas o contexto técnico necessário, como Windows ou Linux, backend gráfico, compositor e tipo de ambiente. Use caminhos relativos ou marcadores como `<workspace>`.

Revise o diff, a mensagem do commit e os anexos antes de publicar. Retire caminhos absolutos, nomes de contas locais, nomes de máquinas, identificadores de dispositivos, dados de configuração pessoal e segredos. Prefira logs e métricas de CI ou de um ambiente de referência autorizado. Ao registrar um benchmark local, publique a carga, o método e resultados agregados. Use o endereço `noreply` do GitHub como autor se quiser manter seu e-mail privado.

## Pull requests

1. Abra uma issue para discutir mudanças amplas e acertar o escopo antes de implementar. Para uma correção pequena, o próprio pull request pode descrever o problema.
2. Trabalhe em uma branch própria. Se você contribui de fora, use um fork e abra o pull request para a branch `main` deste repositório.
3. Preencha o modelo do pull request com o objetivo, os testes executados e os links para issues e ADRs relacionados. Mudanças em contratos entre módulos devem identificar consumidores e impacto de compatibilidade.
4. Resolva as conversas de revisão. A CI obrigatória verifica Rust no Ubuntu e no Windows e Vulkan em Wayland e X11. A branch precisa estar em dia com `main` antes do merge.

## Branches

- `main` contém as mudanças integradas. Ela é a base dos pull requests.
- Crie uma branch por mudança. Use um nome que descreva o assunto, como `feat/game-input`, `fix/wayland-capture` ou `docs/setup`. Use rascunho quando ainda estiver trabalhando e quiser compartilhar o progresso.
- Se a base avançar, incorpore a versão atual de `main` à sua branch antes do merge. O GitHub remove automaticamente branches internas elegíveis após a integração. Para branches de forks, o autor decide quando removê-las.

## Manutenção na fase alfa

[@levy3497](https://github.com/levy3497) é o mantenedor responsável pela triagem, pelas decisões sobre escopo e compatibilidade e pelos merges. Qualquer pessoa pode relatar um problema, propor uma mudança, abrir um pull request ou participar da revisão. Pessoas e agentes que preparam patches seguem o mesmo fluxo de contribuição. A decisão de integrar uma mudança cabe ao mantenedor.

A regra da `main` exige pull request, CI verde e conversas resolvidas. Ela bloqueia push direto, force push e exclusão, inclusive para administradores. A regra está configurada com zero aprovações obrigatórias enquanto há um único mantenedor. Assim ele pode integrar seus próprios pull requests pelo fluxo protegido. Quando houver um segundo mantenedor com acesso de escrita, os mantenedores devem revisar esta política e avaliar exigir uma aprovação independente.

O [guia de manutenção](MAINTAINERS.md) mostra como encaminhar mudanças por área e acompanhar regressões depois de integrar um PR.

Para a T6, abra issues separadas para propostas de resolução e redimensionamento, sombras, efeitos visuais e áudio. Vincule cada implementação à sua issue e registre um critério observável de aceite.

A licença atual do repositório é MIT. Contribuições devem ser compatíveis com essa licença.
