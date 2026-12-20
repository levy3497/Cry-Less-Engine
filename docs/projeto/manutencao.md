# Manutenção da Cry Less Engine

A equipe de manutenção coordenou a triagem, as decisões de compatibilidade e as integrações na `main`. O [fluxo de contribuição](../../CONTRIBUTING.md) reuniu os procedimentos para propor, testar e revisar mudanças.

| Área | Caminhos principais |
| --- | --- |
| Runtime e cenas | `src/runtime.rs`, `src/scene/`, fixtures e testes da CLI |
| Renderização e plataformas | `src/render/`, `ci/display.sh` e testes gráficos |
| Sessão e MCP | `src/session/`, `tools/mcp/` e testes do protocolo |
| Integração e documentação | `.github/`, `ci/` e `docs/` |

## Da proposta ao acompanhamento

Mantenha dados de computadores pessoais, perfis e logs brutos fora de issues, PRs e commits. Veja a [política de contribuição](../../CONTRIBUTING.md#informações-públicas).

1. Abra uma issue para discutir mudanças amplas. Abra um PR pequeno com o problema, o resultado esperado e a validação correspondente. Cite as áreas afetadas quando a mudança cruzar contratos.
2. Peça revisão na área afetada e responda às observações no PR.
3. Integre pela `main` protegida depois de resolver as conversas e passar na CI. Para mudanças em contratos, registre a decisão e a migração junto do código.
4. Quando aparecer uma regressão, vincule a issue à alteração que a introduziu e registre uma reprodução sanitizada. Priorize corrigir ou reverter a mudança e adicione um teste que cubra o caso.
