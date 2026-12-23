# Contribuindo

A Cry Less Engine está em alfa inicial. As interfaces e os formatos podem mudar enquanto as provas técnicas validam a engine. Ao alterar um contrato, descreva o impacto nos consumidores e como migrar.

## Antes de propor uma mudança

1. Leia a [apresentação do repositório](README.md), a [visão do projeto](docs/projeto/visao.md) e a [arquitetura da engine](docs/projeto/arquitetura.md).
2. Confira os [registros de decisão](docs/decisoes/README.md).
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
- Use as interfaces públicas para criar projetos e conteúdo. Altere o runtime apenas para implementar capacidades gerais ausentes, com contrato e teste de regressão.

## Código e validação

Cada mudança deve indicar como foi validada. Use testes, builds e inspeções adequados ao escopo. Informe os comandos, os resultados sanitizados e as lacunas de cobertura. Não esconda falhas conhecidas.

## Informações públicas

Issues, pull requests, commits e anexos são públicos. Inclua apenas revisão, reprodução mínima e resultados sanitizados. Informe sistema e backend só se forem necessários para entender o problema.

Não publique configurações pessoais, relatórios de coleta, testes de desempenho de computadores pessoais, logs brutos ou capturas do desktop. Use caminhos relativos ou marcadores. Revise também o diff, os anexos e a mensagem de commit antes de publicar.

## Pull requests

1. Abra uma issue para discutir mudanças amplas e acertar o escopo antes de implementar. Para uma correção pequena, o próprio pull request pode descrever o problema.
2. Trabalhe em uma branch própria, a partir da base correta indicada abaixo. Se você contribui de fora, use um fork.
3. Preencha o modelo do pull request com o objetivo, os testes executados e os links para issues e ADRs relacionados. Mudanças em contratos entre módulos devem identificar consumidores e impacto de compatibilidade.
4. Resolva as conversas de revisão. A CI obrigatória verifica Rust no Ubuntu e no Windows e Vulkan em Wayland e X11; na `next`, uma mudança restrita à engine nova roda só os testes dela. Para a `main`, a branch precisa estar em dia com a base antes do merge; para a `next`, não. Mudanças após a revisão devem ser reavaliadas.

## Branches

- `main` é a linha de marcos promovidos pelo mantenedor, não a base de desenvolvimento.
- `next` é a linha contínua de desenvolvimento e integra todas as mudanças, inclusive correções urgentes, documentação e manutenção. Crie a branch a partir de `origin/next` e abra o PR contra `next`.
- Apenas a `next` deste repositório pode promover uma série para `main` por PR. Depois da promoção, sincronize `main` com `next` por PR antes de iniciar outra série.
- Use `subsistema/tipo/assunto` em minúsculas, por exemplo `physics/feat/colisao`, `render/fix/sombras` ou `infra/ci/promocao-next`. Consulte os tipos em [manutenção](docs/projeto/manutencao.md).
- Na `next`, atualize a branch só quando houver conflito ou a mudança depender do que entrou; depois de mesclar em série, confira a CI do push. O GitHub pode remover branches de tarefa após a integração. Preserve as branches permanentes `main` e `next`; nunca use force push para corrigir uma regressão nelas.

## Manutenção na fase alfa

A manutenção é responsável pela triagem, pelas decisões sobre escopo e compatibilidade e pelos merges. Qualquer pessoa pode relatar um problema, propor uma mudança, abrir um pull request ou participar da revisão. Pessoas e agentes que preparam patches seguem o mesmo fluxo de contribuição. O autor de uma mudança não é seu único avaliador. O mantenedor decide a integração e promoção de cada série; pode delegar responsabilidades com escopo explícito.

A proteção de `main` e `next` exige pull request, CI verde e conversas resolvidas. Ela bloqueia push direto, force push e exclusão, inclusive para administradores. A regra está configurada com zero aprovações obrigatórias enquanto há um único mantenedor. Assim ele pode integrar seus próprios pull requests pelo fluxo protegido. Quando houver um segundo mantenedor com acesso de escrita, os mantenedores devem revisar esta política e avaliar exigir uma aprovação independente.

O [guia de manutenção](docs/projeto/manutencao.md) mostra como encaminhar mudanças por área e acompanhar regressões depois de integrar um PR.

Vincule mudanças de comportamento a seus critérios de aceite. Não implemente uma reescrita ampla em um PR de correção ou documentação.

A licença atual do repositório é MIT. Contribuições devem ser compatíveis com essa licença.
