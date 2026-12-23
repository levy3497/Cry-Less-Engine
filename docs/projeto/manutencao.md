# Manutenção da Cry Less Engine

O [fluxo de contribuição](../../CONTRIBUTING.md) define os princípios, proteção da linha principal e política de informações públicas. Esta página descreve a responsabilidade por áreas e o ciclo de integração. O modelo se inspira na integração por subsistemas do kernel Linux, sem exigir repositórios ou mantenedores permanentes para cada área.

## Áreas de revisão

| Área | Caminhos principais | Verificação específica |
| --- | --- | --- |
| Runtime, cena e projeto | `src/runtime.rs`, `src/project.rs`, `src/scene/`, `src/main.rs` | Identidade, orçamento, persistência e compatibilidade |
| Renderização e plataformas | `src/render/`, `ci/display.sh` | Geometria, passes, buffers, sombra, captura, offscreen e backends |
| Assets e animação | `src/import.rs`, `src/model.rs`, `src/animation.rs` | Validação, isolamento, catálogo, hierarquia e pose |
| Simulação e física | `src/simulation.rs`, `src/terrain.rs`, `src/game.rs` | Tick, colisões, determinismo e replay |
| Áudio | `src/audio.rs` | Eventos, orçamento e execução sem dispositivo |
| Sessão, MCP e segurança | `src/session/`, `tools/mcp/`, testes do protocolo | Schema, revisões, permissões, limites e recuperação |
| Integração e documentação | `.github/`, `ci/`, `tests/`, `docs/`, manifestos e lockfile | CI, testes independentes, dependências, ADRs e documentação |

O mapa não altera ownership do código nem cria crates. Mudanças que cruzam áreas precisam identificar os consumidores e rever o contrato com as áreas afetadas.

## Papéis

- **Autor:** implementa uma mudança pequena em branch e checkout próprios. Indica escopo, revisão, testes, lacunas e forma de reversão.
- **Revisor:** avalia o diff e reproduz as evidências em contexto separado. Não aceita apenas o relato do autor; verifica casos negativos e contratos. Um agente não pode ser o autor e único avaliador da mesma mudança.
- **Integrador:** organiza dependências entre PRs, confirma CI e estado atualizado da base, resolve conflitos sem alterar contratos silenciosamente.
- **Mantenedor:** decide escopo, compatibilidade e promoção. Enquanto houver uma única conta mantenedora, a revisão por outro agente é registrada como evidência técnica, não como uma aprovação GitHub independente fictícia.

## Ciclo de integração

A integração contínua passa por `next` em todas as áreas. `main` recebe somente marcos promovidos pelo mantenedor; ficar atrás de `next` entre promoções é esperado. A primeira parte do nome agrupa o trabalho por subsistema, por exemplo `physics`, `render`, `runtime`, `simulation`, `assets`, `audio` ou `infra`. Os tipos aceitos são `feat`, `fix`, `docs`, `test`, `refactor`, `ci`, `chore`, `perf`, `build` e `revert`. Use letras minúsculas sem acentos, dígitos e hífens. O subsistema começa por letra e o assunto por letra ou dígito.

```text
<subsistema>/<tipo>/<assunto> -> PR -> next -> PR de promoção -> main
physics/feat/colisao          -> PR -> next
render/fix/sombras            -> PR -> next
```

1. **Proposta:** uma issue para mudanças amplas; correção pequena pode ser descrita no PR. Defina o problema, capacidade geral ausente e critério observável. Se a capacidade existe, ajuste o projeto sem editar o runtime.
2. **Implementação:** branch curta por tarefa, da base adequada. Mudança de API, persistência, representação gráfica ou segurança exige ADR quando altera decisão arquitetural. Identifique migração e consumidores.
3. **Verificação:** PR pequeno, com revisão de área e testes positivos e negativos. Preserve os oráculos contra mudanças silenciosas; alterações intencionais de contrato exigem revisão explícita. CI verde no último head não substitui validação de comportamento.
4. **Integração:** integre funcionalidades uma por vez, validando a combinação com a base atual. Se surgir uma regressão, suspenda novas integrações e corrija ou reverta a causadora.
5. **Promoção:** congele novas mudanças da série candidata; abra PR `next` → `main`. A promoção é a verificação completa da engine antiga, que a `next` dispensa quando a mudança só toca a engine nova. Valide a revisão exata e, se a base ou o head mudar, repita as verificações afetadas. Use merge commit para preservar ancestralidade da branch de integração; não faça squash nem rebase de toda a série. Verifique a CI na `main` após a integração e sincronize `main` → `next` por PR antes da próxima série. Não publique release a partir de candidata com regressões.
6. **Regressão publicada:** suspenda promoções, abra uma correção ou reversão a partir de `next` e valide a série antes da promoção. Uma urgência não dispensa os checks.

Preserve a proteção das branches permanentes, inclusive contra exclusão automática. Não reescreva seu histórico. Uma nova árvore permanente por subsistema só se justifica quando houver volume e mantenedores reais suficientes.

## Gates de qualidade

Os quatro checks de [CI](../../.github/workflows/ci.yml) são obrigatórios nas duas linhas: Rust / ubuntu-24.04, Rust / windows-2025, Vulkan / wayland e Vulkan / x11. O [guia de desenvolvimento](../guias/desenvolvimento.md#integração-contínua) descreve sua reprodução e quando a `next` dispensa a engine antiga. O [fluxo de integração](../../.github/workflows/integration.yml) exige `Integration source` em `next` e `Promote from next` em `main`. Para sincronizar após uma promoção, use a própria `main` como origem do PR para `next`.

- Render: resultados positivos e negativos de imagem; instâncias, culling e sombra; rejeição explícita de orçamento excedido.
- Assets: arquivos malformados, referências inválidas, limites, contenção de caminhos e rejeição atômica.
- Sessão/MCP: paridade de contratos, paginação, erros estruturados, revisões, timeout e papéis.
- Simulação/áudio/animação: checkpoints reproduzidos em processo novo e alteração deliberada de entrada; eventos, pose e execução sem dispositivo.
- Dependências e CI: lockfile, licença, portabilidade e revisão independente de alterações nos verificadores. Preserve permissões mínimas no workflow.

Distinguir testes headless, Vulkan por software, GPU física e dispositivos de áudio. Não contabilize como execução um teste ignorado por falta de adapter. Indique as lacunas de cobertura, sem publicar especificações pessoais, caminhos absolutos, logs brutos ou resultados de computadores pessoais.

## Critério de generalidade e piloto

O objetivo é que projetos usem a versão compilada do motor e contratos públicos, sem reescrever o núcleo para cada cena. Mudanças do runtime devem acrescentar capacidades de uso geral. Integre séries curtas de funcionalidades e correções verificáveis. Avalie regressões, conflitos e retrabalho após promoções antes de acrescentar burocracia.

Referência de processo: [documentação do kernel Linux](https://docs.kernel.org/translations/pt_BR/process/2.Process.html).
