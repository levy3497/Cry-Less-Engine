# Ferramentas para agentes

A capacidade de agentes controlarem a engine é parte central do projeto, não um complemento de editor.

## Implementação atual

[O contrato local de cenas](SCENES.md) permite validar, editar, inspecionar e renderizar objetos e câmera. No modo em lote, o estado é passado explicitamente entre processos. A [sessão MCP](MCP.md) mantém o estado em memória enquanto o cliente está conectado. Veja o [guia de instalação](GETTING_STARTED.md) e a [demonstração reproduzível](PROOF_OF_CONCEPT.md).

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
- A CLI e o adaptador MCP compartilham a sessão Rust, conforme o [ADR 0005](adr/0005-local-session.md).

## Segurança e autonomia

A proposta de autonomia distingue correções locais, testes e implementação delimitada de mudanças que alteram arquitetura, tecnologia fundamental ou direção do projeto. O [ADR 0002](adr/0002-mvp-platform.md) documenta a delegação técnica pelo mantenedor.

Agentes não devem compartilhar arquivos em edição sem coordenação. Branches, commits pequenos, revisão e validação são salvaguardas propostas. O modelo de permissões da API ainda precisa ser especificado.

## Validação

O agente deve receber evidências produzidas pelo runtime e pelas ferramentas, não apenas a afirmação do agente que implementou a mudança. Combinar logs, testes, métricas e inspeção visual quando aplicável.

## Decisões pendentes

- Edição durante a execução e suporte a vários clientes simultâneos.
- Autenticação, permissões, sandbox e auditoria.
- Orquestrador e modelos.
- Formato de tarefas e coordenação entre agentes.
- Gestão de contexto, custos e limites de paralelismo.
