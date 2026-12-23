# ADR 0001: Princípios de projeto

> **Estado da implementação:** Os princípios permanecem válidos. O fluxo de integração atual está em [CONTRIBUTING](../../CONTRIBUTING.md).

- **Estado:** Aceita como direção inicial
- **Data:** 2026-12-18

## Contexto

O projeto busca uma engine generalista que agentes de IA possam operar, mantendo o uso de recursos observável e controlado. A documentação de origem registrava princípios de alto nível, mas não uma arquitetura implementada.

## Decisão

Adotar como direção de projeto:

1. Rust como linguagem principal planejada.
2. Windows e Linux como plataformas-alvo.
3. Operabilidade por agentes como requisito central.
4. Eficiência de RAM e VRAM como preocupação arquitetural, com metas baseadas em medição.
5. Arquitetura modular e runtime separado das ferramentas de desenvolvimento.
6. Bibliotecas externas permitidas mediante justificativa técnica.
7. Assembly fora do escopo atual.
8. Suporte generalista, avaliado com casos funcionalmente distintos.
9. Mudanças arquiteturais e substituições de tecnologias fundamentais devem ser documentadas e escaladas para aprovação.

Este ADR não aprova wgpu, ECS, física, scripting, formatos de assets ou modelos de IA específicos.

## Consequências

- Protótipos devem gerar evidência antes de decisões técnicas irreversíveis.
- A estrutura Rust será criada depois de identificar fronteiras úteis, evitando crates vazios.
- Documentos de subsistemas devem marcar explicitamente decisões pendentes.
- Comparações técnicas devem usar método e condições equivalentes.

## Reavaliação

Revisar quando os protótipos iniciais revelarem limites de desempenho, portabilidade ou operabilidade que entrem em conflito com estes princípios.
