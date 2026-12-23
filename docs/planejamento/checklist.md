# Checklist de integração

Use esta lista para avaliar uma alteração ou série. O [roadmap](../projeto/roadmap.md) contém a ordem dos marcos; as [issues](https://github.com/levy3497/Cry-Less-Engine/issues) contêm o progresso. Não duplique status aqui.

- [ ] Escopo e revisão de `next` identificados; trabalho existente preservado.
- [ ] Contrato e consumidores identificados; migração explícita se houver quebra.
- [ ] Caso mínimo com resultado esperado e controle negativo.
- [ ] Build e testes aplicáveis com lockfile; mesmos critérios antes e depois.
- [ ] Mutações inválidas preservam estado; revisão, permissões e limites continuam ativos.
- [ ] JSON compacto, leitura seletiva e diagnóstico estruturado preservados quando afetados.
- [ ] Prova usa dados e o runtime geral, sem lógica de um jogo no núcleo.
- [ ] Verificações gráficas e de áudio distinguem headless, render por software e dispositivos físicos.
- [ ] Documentação, referência e ADR atualizados; sem dados de computadores pessoais ou medições brutas.
- [ ] PR para `next` com revisão e checks exigidos. Riscos e lacunas registradas.

Para promoção: verificar a série exata, os critérios do marco, o estado de `main` e a revisão independente conforme [manutenção](../projeto/manutencao.md). Somente o mantenedor decide promover.

Os checklists dos ciclos anteriores pertencem ao [histórico](../README.md#histórico).
