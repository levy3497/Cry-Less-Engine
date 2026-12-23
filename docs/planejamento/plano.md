# Plano de implementação

O [roadmap](../projeto/roadmap.md) é a fonte de direção e marcos. Use as issues e pull requests para o estado de cada tarefa. Este plano descreve a sequência técnica e não repete a lista de capacidades já disponíveis.

## M0 · Base comum

1. Conferir a revisão de `next`, tarefas abertas e alterações em andamento antes de abrir outra branch.
2. Reproduzir build, testes de sessão, contratos MCP, abertura de projetos e pacote. Separar resultado em software de hardware físico.
3. Preservar os contratos de edição por revisão, respostas delta, defaults omitidos, formas e modelos compactos. Verificar limites, paridade entre implementação e documentação e recuperação após resposta perdida.
4. Registrar lacunas por subsistema com caso reproduzível. Integrar correções pequenas antes de ampliar o escopo.

## M1 · Sistemas fundamentais

| Área | Próxima fatia | Teste mínimo |
| --- | --- | --- |
| Física | Evoluir a configuração de movimento, consultas e contatos com Rapier | Colisores, sensores, queda, pulo, reset e entradas inválidas |
| Autoria e simulação | Compor dados, ações e condições sem acoplar a lógica de um jogo ao runtime | Instâncias, gatilhos e mudança de cena preservam identidade e estado autorado |
| Assets e render | Melhorar o subconjunto de importação e a coerência de materiais e iluminação | Recursos simples, padrões locais e erros de arquivo sem publicação parcial |
| Animação | Validar clipes, transições e deformação com recursos independentes | Poses e transições por entidade; reset e passes de cor/profundidade coerentes |
| Áudio | Preservar a distinção entre evento lógico e reprodução; evoluir quando a fixture exigir | Cues distintos, pausa, reset, falta de dispositivo e limites |

Implementar um contrato por vez, mantendo a compatibilidade onde possível. Quando houver uma quebra deliberada, documentar a migração. Não ampliar limites ou adicionar dependências sem demonstrar o requisito.

## M2 · Composição de sistemas

Validar interfaces entre física, apresentação, ações, áudio, catálogo e armazenamento. Usar cenas técnicas pequenas, não jogos complexos. Repetir entradas em lotes equivalentes e verificar estado, eventos, conflitos, reset e reabertura. Medir gargalos antes de otimizar.

- Física → pose → desenho e sombra.
- Ações → condições e temporizador → eventos e áudio.
- Assets/modelos → cena → edição seletiva → salvamento, pacote e reabertura.

Usar o [mesmo binário](../guias/testes-funcionais.md) em projetos diferentes. Uma alteração em conteúdo não deve exigir compilar o runtime novamente. Se um teste revelar lacuna de uso geral, tratar essa capacidade em PR independente.

## Integração

Siga [CONTRIBUTING](../../CONTRIBUTING.md) e o [guia de manutenção](../projeto/manutencao.md). Todos os PRs de desenvolvimento vão para `next`. A promoção de uma série para `main` é decisão do mantenedor e precisa das verificações correspondentes. Não usar este plano como diário de execução nem como autorização para reescrever sistemas.
