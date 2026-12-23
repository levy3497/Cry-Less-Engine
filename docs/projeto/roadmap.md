# Roadmap

A prioridade da Cry Less Engine é uma base generalista, confiável e leve. A engine está em alfa inicial. O desenvolvimento contínuo acontece em `next`; `main` recebe séries quando o mantenedor decide que um marco está pronto. Não há calendário de lançamento nem promessa de paridade com outras engines.

## Estado atual

As capacidades abaixo estão integradas na linha de desenvolvimento. O README e os guias acompanham o código da branch em que são lidos; para a última série promovida, consulte [main](https://github.com/levy3497/Cry-Less-Engine/tree/main).

| Área | Disponível | Limite atual |
| --- | --- | --- |
| Runtime | Windows/Linux, CLI, janela, headless, pacote de projeto e criação de projetos | Verificação gráfica em CI por software; hardware físico requer testes próprios |
| Autoria | Cenas JSON compactas, formas prontas, modelos reusáveis, defaults omitidos, leitura por ID e edição por delta | Modelos não são subcenas hierárquicas; referências e limites são validados |
| Simulação | 60 Hz, ações, sinais, contadores, condições, timers, sensores, presença, mudança de cena, timeline e câmera | Comportamentos declarativos limitados; não é uma linguagem de scripting |
| Física | Rapier, colisores primitivos, um ator cinemático, gravidade/pulo/diagonal opcionais e corpos dinâmicos | Limites deliberados de 32 colisores e 16 dinâmicos; não é física geral completa |
| Render | Malhas e instâncias, culling, materiais locais, sol com sombras, ambiente e quatro luzes pontuais | Só o sol projeta sombra; importação de textura GLB limitada |
| Assets e pose | Catálogo, importador WASM isolado, PNG de cor base, clipes nomeados e transições | Subconjunto GLB: um skin, canais LINEAR de rotação/translação; sem PBR completo |
| Áudio e interface | Cues WAV, texto na tela e progresso por nomes salvos | Uma voz de áudio; progresso limitado, não savegame completo |
| Agentes | MCP local, diagnóstico, consulta textual de execução, histórico com cursor e autorização por papel | A descrição textual não demonstra oclusão ou iluminação; pixels são para validar aparência |

Detalhes: [cenas](../referencia/cenas.md), [MCP](../referencia/mcp.md), [arquitetura](arquitetura.md) e [ADRs](../decisoes/README.md).

## Marcos de desenvolvimento

Os nomes abaixo agrupam entregas por resultado observável. O acompanhamento de tarefas ocorre em [Issues](https://github.com/levy3497/Cry-Less-Engine/issues) e [Milestones](https://github.com/levy3497/Cry-Less-Engine/milestones). Um marco não está concluído apenas porque suas alterações foram integradas em `next`.

### M0 · Consolidação da fundação

**Em andamento.** Conferir contratos vigentes, reunir evidências e preservar o formato compacto de cena e as interfaces de observação já disponíveis. Manter a documentação na revisão correta e validar projetos pequenos em build reproduzível.

**Aceite:** configuração e build nos alvos existentes, testes de regressão verdes, consultas seletivas e edição transacional sem regressão, limites e lacunas documentados.

### M1 · Sistemas fundamentais

**Próximo.** Evoluir em recortes independentes colisões e movimento, autoria e ações, importação de materiais, animação e áudio. Usar bibliotecas Rust já existentes quando atendam aos critérios de licença, segurança e manutenção. Não recomeçar o runtime nem substituir sistemas integrados sem necessidade demonstrada.

**Aceite:** uma prova mínima positiva e negativa por capacidade, no mesmo binário, com contrato de dados explícito e custo de recursos observado.

### M2 · Composição de sistemas

**Seguinte.** Fechar os contratos entre física, pose e render; ações, eventos e áudio; catálogo, persistência e execução. Verificar recuperação, reset, repetição e custos de escala sem construir uma vitrine ou jogo complexo.

**Aceite:** fixtures técnicas independentes reproduzíveis, invariantes testados, pacote aberto fora do checkout e cobertura física identificada quando disponível. Ausência de hardware não deve ser apresentada como teste realizado. A decisão de promoção permanece com o mantenedor.

## Como escolher a próxima alteração

O [plano de implementação](../planejamento/plano.md) descreve a ordem e as fronteiras; o [checklist](../planejamento/checklist.md) define a verificação de cada série. As [decisões](../decisoes/README.md) registram critérios específicos. Desenvolvimento por PR para `next`, sem atalhos para `main`. Por ora, não fazem parte do ciclo TechDemos, jogos complexos ou novas plataformas.

Os ciclos T4, T5, T5 Nightly e T6 são [histórico](../README.md#histórico), não tarefas em aberto.
