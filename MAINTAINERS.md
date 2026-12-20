# Manutenção da Cry Less Engine

[@levy3497](https://github.com/levy3497) coordena a triagem, as decisões de compatibilidade e as integrações na `main`. Neste alfa, o mesmo mantenedor recebe todas as áreas. A comunidade pode propor, testar e revisar mudanças públicas pelo [fluxo de contribuição](CONTRIBUTING.md).

| Área | Caminhos principais |
| --- | --- |
| Runtime e cenas | `src/runtime.rs`, `src/scene/`, fixtures e testes da CLI |
| Renderização e plataformas | `src/render/`, `ci/display.sh` e testes gráficos |
| Sessão e MCP | `src/session/`, `tools/mcp/` e testes do protocolo |
| Integração e documentação | `.github/`, `docs/`, `tasks/` e guias da raiz |

## Da proposta ao acompanhamento

Mantenha dados de computadores pessoais, perfis e logs brutos fora de issues, PRs e commits. Veja a [política de contribuição](CONTRIBUTING.md#informações-públicas).

1. Abra uma issue para discutir mudanças amplas. Abra um PR pequeno com o problema, o resultado esperado e a validação correspondente. Cite as áreas afetadas quando a mudança cruzar contratos.
2. Peça revisão na área afetada e responda às observações no PR. Quando houver mantenedores de área, registre seus nomes aqui e os caminhos correspondentes em `.github/CODEOWNERS`.
3. Integre pela `main` protegida depois de resolver as conversas e passar na CI. Para mudanças em contratos, registre a decisão e a migração junto do código.
4. Quando aparecer uma regressão, vincule a issue à alteração que a introduziu e registre uma reprodução sanitizada. Priorize corrigir ou reverter a mudança e adicione um teste que cubra o caso.

O fluxo se inspira na responsabilidade por subsistema, na revisão pública e no acompanhamento após integração usados pelo kernel Linux. [Processo de desenvolvimento do kernel](https://docs.kernel.org/process/2.Process.html) · [Acompanhamento após integração](https://docs.kernel.org/process/6.Followthrough.html)
