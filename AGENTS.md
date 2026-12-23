# Instruções de contribuição para agentes

Leia [CONTRIBUTING.md](CONTRIBUTING.md) e [manutenção](docs/projeto/manutencao.md) antes de trabalhar. Estes documentos definem o fluxo de branches, os contratos e os critérios de integração.

- Confira `origin/next`, branch, revisão atual, estado do checkout e escopo. Preserve alterações alheias; não faça reset, clean, rebase forçado ou checkout destrutivo em trabalho compartilhado. Use branch/worktree separada por tarefa.
- Use as interfaces públicas para desenvolver projetos; prefira o JSON compacto, leitura seletiva e validação por texto quando a pergunta não depender de pixels. Não altere o runtime para inserir uma regra específica de jogo, cena ou asset. Uma capacidade ausente deve ser tratada como mudança geral, com critério de aceite.
- Mantenha as alterações pequenas e limitadas à área acordada. Quando cruzar contratos, identifique consumidores e registre a decisão e migração. Não modifique condições de teste para ocultar regressões.
- Execute os testes aplicáveis com o lockfile existente. Informe comandos, resultados, lacunas e controles negativos. Não alegue cobertura gráfica física a partir de teste por software.
- Abra PR de desenvolvimento contra `next`; `main` recebe apenas promoções de marcos decididas pelo mantenedor. Verifique o diff e as conversas; não faça push direto, force push ou merge de sua própria mudança sem a decisão do mantenedor e as verificações exigidas.
- Nunca publique dados do computador pessoal, caminhos absolutos, credenciais, logs brutos ou relatórios locais de desempenho. A documentação deve distinguir contratos atuais de propostas e não duplicar políticas já existentes.
