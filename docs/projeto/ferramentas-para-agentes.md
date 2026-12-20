# Ferramentas para agentes

A capacidade de agentes controlarem a engine é parte central do projeto, não um complemento de editor.

## Visão proposta

Uma execução da Cry Less deve poder virar um experimento que uma pessoa, outro agente ou a CI consiga repetir e verificar. O agente usa a engine para observar as regras em ação, encontrar uma falha, reproduzi-la com poucas entradas e comparar uma correção com o comportamento anterior. O resultado inclui o caso de reprodução, os dados observados e a mudança proposta.

- **Reprodução independente.** Identificar revisão, estado inicial, entradas, passos e semente quando relevante. Guardar propriedades verificáveis e a primeira divergência observada.
- **Observação seletiva.** Consultar estado e eventos por entidade, sistema ou intervalo de passos. Explicações de colisão, transição ou vitória devem se apoiar em dados emitidos pelo sistema responsável. Registrar quando falta observação para identificar a causa.
- **Experimentação isolada.** Comparar variantes a partir de condições equivalentes, com limites de passos, tempo e recursos. As tentativas usam cópias descartáveis. As mudanças para integrar passam pelo fluxo de revisão do projeto.
- **Runtime leve.** Usar simulação sem janela para regras de jogo, projeções resumidas para consultas frequentes e captura quando a pergunta depender de pixels. Começar com reexecução a partir da origem. Avaliar pontos de restauração onde a reexecução se mostrar cara.
- **Evidência que sobrevive à sessão.** Um caso reduzido pode virar uma regressão em CI. CLI e MCP são caminhos para o mesmo resultado verificável. Modelos e orquestração permanecem na camada de ferramentas.

O jogo de referência demonstra parte dessa direção em um cenário específico. A reprodução geral, a inspeção por sistema e os experimentos com variantes são propostas. O [ensaio de regressão conduzido por agente](../validacao/ensaios-com-agentes.md) descreve como testar a visão com uma falha desconhecida.

## Implementação atual

[O contrato local de cenas](../referencia/cenas.md) permite validar, editar, inspecionar e renderizar objetos e câmera. No modo em lote, o estado é passado explicitamente entre processos. A [sessão MCP](../referencia/mcp.md) mantém o estado em memória enquanto o cliente está conectado. Veja o [guia de instalação](../guias/instalacao.md) e a [demonstração reproduzível](../historico/prova-de-conceito.md).

## Capacidades pretendidas

- Criar projetos, cenas e entidades.
- Adicionar ou alterar componentes e transformações.
- Importar e consultar assets.
- Configurar materiais, shaders, câmeras e iluminação.
- Executar o jogo e testes.
- Inspecionar estados e receber diagnósticos.
- Obter métricas, imagens e sequências para validação.

## Princípios da interface

- Operações pequenas, declarativas e validadas.
- Entrada e saída com esquema documentado e versionado.
- Erros estruturados com contexto e possibilidade de recuperação.
- Identificadores estáveis e referências explícitas.
- Resultados que permitam verificar o estado efetivo após uma mutação.
- A CLI e o adaptador MCP compartilham a sessão Rust, conforme o [ADR 0005](../decisoes/0005-local-session.md).

## Segurança e autonomia

A proposta de autonomia distingue correções locais, testes e implementação delimitada de mudanças que alteram arquitetura, tecnologia fundamental ou direção do projeto. O [ADR 0002](../decisoes/0002-mvp-platform.md) documenta a delegação técnica pelo mantenedor.

Agentes não devem compartilhar arquivos em edição sem coordenação. Branches, commits pequenos, revisão e validação são salvaguardas propostas. O modelo de permissões da API ainda precisa ser especificado.

## Validação

O agente deve receber evidências produzidas pelo runtime e pelas ferramentas, não apenas a afirmação do agente que implementou a mudança. Em material público, prefira casos mínimos, testes automatizados e resultados de CI sanitizados. Não publique dados de desktops ou logs brutos.

## Decisões pendentes

- Edição durante a execução e suporte a vários clientes simultâneos.
- Autenticação, permissões, sandbox e auditoria.
- Orquestrador e modelos.
- Formato de tarefas e coordenação entre agentes.
- Gestão de contexto, custos e limites de paralelismo.
